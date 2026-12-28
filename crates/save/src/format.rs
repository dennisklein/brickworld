//! The layout of the world file, `save.bin`. The browser storage keeps the same bytes.
//!
//! ```text
//! "BRKW"   4 bytes
//! version  u16
//! check    u32, the CRC-32 of the body
//! body     see `write_body` and `read_v1`
//! ```
//!
//! Numbers are little-endian. "varint" is an unsigned number with 7 bits in each byte,
//! and "zigzag" is a signed number as a varint. A brick has the number of a text in a
//! list of part ids, because a `PartIndex` is valid only for one brick pack.
//!
//! VERSIONS. A released version never changes. For a new layout, increase
//! `SAVE_VERSION`, write the new body, and keep the reader of each older version.
//!
//! The data can come from any file that the player opens, so the reader examines each
//! value. `World::load` accepts all worlds that [`decode`] returns.

use brick_core::camera::CameraPose;
use brick_core::colors::ColorId;
use brick_core::glam::{DQuat, DVec3, IVec3};
use brick_core::pack::{BrickPack, PartIndex};
use brick_core::rot::Rot;
use brick_core::save::{SAVE_MAGIC, SAVE_VERSION, WorldSave};
use brick_core::terrain::{BlockValue, ChunkEdits, ChunkPos, TerrainEdits};
use brick_core::units::{CHUNK_STUDS, WORLD_HEIGHT_PLATES};
use brick_core::world::{
    Brick, BrickId, Frame, GameObject, ObjectId, SceneryKey, World, WorldSnapshot,
};
use std::collections::{BTreeSet, HashMap};

const HEADER_BYTES: usize = 10;
const CELLS_IN_CHUNK: u32 = (CHUNK_STUDS * CHUNK_STUDS * WORLD_HEIGHT_PLATES) as u32;
/// Positions and chunk numbers stay below this, so later sums cannot overflow.
const POSITION_LIMIT: i32 = 1 << 29;
const CHUNK_LIMIT: i32 = POSITION_LIMIT / (CHUNK_STUDS * 20);
/// More changed cells than a player can make. Without a limit, a small file with wrong
/// data could fill the memory.
const TERRAIN_CELL_LIMIT: usize = 1 << 26;
/// Ids stay below this, so there are always free ids for new bricks.
const ID_LIMIT: u32 = 1 << 31;

/// Why bytes are not a world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormatError {
    /// The file is something else.
    NotAWorld,
    /// A newer version of the game wrote it.
    Newer,
    /// It was a world, but its data is not correct.
    Damaged,
}

/// Bricks of a world that the brick pack does not have. The game cannot show them and
/// never shows a substitute (GEN-02). The save module keeps them, so that they are
/// there again when a later brick pack has them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UnknownBricks {
    /// The part id and the brick. The `part` of the brick has no meaning.
    pub bricks: Vec<(String, Brick)>,
    /// Objects of which the pack has no brick.
    pub objects: Vec<GameObject>,
}

/// The numbers of the part ids in a brick pack. A load needs it after the borrow of
/// the pack ends.
pub struct PartIds(HashMap<String, PartIndex>);

impl PartIds {
    /// Collects the ids of a pack.
    pub fn new(pack: &BrickPack) -> Self {
        Self(pack.parts().map(|part| (pack.brick(part).id.clone(), part)).collect())
    }
}

// ---- Write ----

/// Makes the file of a world.
pub fn encode(save: &WorldSave, unknown: &UnknownBricks, pack: &BrickPack) -> Vec<u8> {
    let mut body = Writer(Vec::new());
    write_body(&mut body, save, unknown, pack);
    let mut file = Vec::with_capacity(HEADER_BYTES + body.0.len());
    file.extend(SAVE_MAGIC);
    file.extend(SAVE_VERSION.to_le_bytes());
    file.extend(crc32(&body.0).to_le_bytes());
    file.extend(body.0);
    file
}

fn write_body(w: &mut Writer, save: &WorldSave, unknown: &UnknownBricks, pack: &BrickPack) {
    w.0.extend(save.seed.to_le_bytes());
    w.byte(save.in_studio.into());
    w.pose(&save.camera_world);
    w.pose(&save.camera_studio);
    write_bricks(w, &save.world, unknown, pack);
    write_terrain(w, &save.terrain);
}

fn write_bricks(w: &mut Writer, world: &WorldSnapshot, unknown: &UnknownBricks, pack: &BrickPack) {
    let mut objects: HashMap<ObjectId, u32> = HashMap::new();
    w.number(world.next_id);
    w.byte(world.studio_front);
    w.count(world.objects.len() + unknown.objects.len());
    for object in world.objects.iter().chain(&unknown.objects) {
        objects.insert(object.id, objects.len() as u32);
        w.number(object.id.0);
        w.floats(&object.pos.to_array());
        w.floats(&object.quat.to_array());
        w.byte(object.front);
    }

    // The player can delete the object of an unknown brick. Then the brick goes too.
    let known = world.bricks.iter().filter_map(|b| pack.get(b.part).map(|def| (&*def.id, b)));
    let kept = unknown.bricks.iter().map(|(id, brick)| (&**id, brick));
    let kept = kept.filter(|(_, brick)| match brick.frame {
        Frame::Object(id) => objects.contains_key(&id),
        Frame::World | Frame::Studio => true,
    });
    let bricks: Vec<(&str, &Brick)> = known.chain(kept).collect();
    let mut names: Vec<&str> = Vec::new();
    let mut numbers: HashMap<&str, u32> = HashMap::new();
    for (name, _) in &bricks {
        numbers.entry(name).or_insert_with(|| {
            names.push(name);
            names.len() as u32 - 1
        });
    }
    w.count(names.len());
    for name in names {
        w.count(name.len());
        w.0.extend(name.as_bytes());
    }
    w.count(bricks.len());
    for (name, brick) in bricks {
        w.number(brick.id.0);
        w.number(numbers[name]);
        w.byte(brick.color.index());
        w.byte(brick.rot.index());
        brick.pos.to_array().into_iter().for_each(|v| w.signed(v));
        w.number(match brick.frame {
            Frame::World => 0,
            Frame::Studio => 1,
            Frame::Object(id) => 2 + objects[&id],
        });
    }

    w.count(world.scenery_removed.len());
    world.scenery_removed.iter().for_each(|key| w.0.extend(key.0.to_le_bytes()));
    w.count(world.scenery_painted.len());
    for (key, color) in &world.scenery_painted {
        w.0.extend(key.0.to_le_bytes());
        w.byte(color.index());
    }
}

/// Each chunk is a list of runs: cells that follow each other and have the same value.
/// The end of a chunk is a run of length 0. A drag fills large boxes, so runs are short
/// lists also for many cells.
fn write_terrain(w: &mut Writer, terrain: &TerrainEdits) {
    let chunks = || terrain.chunks.iter().filter_map(|edits| Some((edits.chunk?, edits)));
    w.count(chunks().count());
    for (chunk, edits) in chunks() {
        w.signed(chunk.x);
        w.signed(chunk.z);
        let mut cells = edits.indices.iter().zip(&edits.values).peekable();
        let mut end = 0;
        while let Some((&start, value)) = cells.next() {
            let mut length = 1;
            while cells.next_if(|&(&i, v)| i == start + length && v == value).is_some() {
                length += 1;
            }
            w.number(length);
            w.number(start - end);
            w.byte(*value);
            end = start + length;
        }
        w.number(0);
    }
}

struct Writer(Vec<u8>);

impl Writer {
    fn byte(&mut self, value: u8) {
        self.0.push(value);
    }

    fn number(&mut self, mut value: u32) {
        while value >= 0x80 {
            self.0.push(value as u8 | 0x80);
            value >>= 7;
        }
        self.0.push(value as u8);
    }

    fn count(&mut self, value: usize) {
        self.number(value as u32);
    }

    fn signed(&mut self, value: i32) {
        self.number(((value << 1) ^ (value >> 31)) as u32);
    }

    fn floats(&mut self, values: &[f64]) {
        values.iter().for_each(|value| self.0.extend(value.to_le_bytes()));
    }

    fn pose(&mut self, pose: &CameraPose) {
        self.floats(&pose.pos.to_array());
        self.floats(&[pose.yaw, pose.pitch]);
    }
}

// ---- Read ----

/// Reads the file of a world.
pub fn decode(file: &[u8], parts: &PartIds) -> Result<(WorldSave, UnknownBricks), FormatError> {
    if !file.starts_with(&SAVE_MAGIC) {
        return Err(FormatError::NotAWorld);
    }
    let (Some(version), Some(check)) = (file.get(4..6), file.get(6..HEADER_BYTES)) else {
        return Err(FormatError::Damaged);
    };
    // The version comes first: a newer version can have a different header after it.
    let read = match u16::from_le_bytes([version[0], version[1]]) {
        0 => return Err(FormatError::Damaged),
        1 => read_v1,
        _ => return Err(FormatError::Newer),
    };
    let body = &file[HEADER_BYTES..];
    if check != crc32(body).to_le_bytes() {
        return Err(FormatError::Damaged);
    }
    let mut reader = Reader(body);
    let (save, unknown) = read(&mut reader, parts).ok_or(FormatError::Damaged)?;
    // The store has the rules for ids and frames. The unknown bricks must obey them too,
    // because a later brick pack can have these bricks.
    let mut all = save.world.clone();
    all.bricks.extend(unknown.bricks.iter().map(|(_, brick)| *brick));
    all.objects.extend(&unknown.objects);
    let consistent = reader.0.is_empty() && World::new().load(&all).is_ok();
    if consistent { Ok((save, unknown)) } else { Err(FormatError::Damaged) }
}

fn read_v1(r: &mut Reader, parts: &PartIds) -> Option<(WorldSave, UnknownBricks)> {
    let seed = u32::from_le_bytes(r.array()?);
    let in_studio = r.byte()? != 0;
    let camera_world = r.pose()?;
    let camera_studio = r.pose()?;
    let (world, unknown) = read_bricks(r, parts)?;
    let terrain = read_terrain(r)?;
    Some((WorldSave { seed, terrain, world, camera_world, camera_studio, in_studio }, unknown))
}

fn read_bricks(r: &mut Reader, parts: &PartIds) -> Option<(WorldSnapshot, UnknownBricks)> {
    let next_id = r.id()?;
    let studio_front = r.byte()? % 4;
    let mut objects = r.list(|r| {
        let id = ObjectId(r.id()?);
        let pos = r.point()?;
        let quat = DQuat::from_array([r.float()?, r.float()?, r.float()?, r.float()?]);
        // A flight adds small rounding errors. More is not a direction.
        let length = quat.length();
        let quat = match (length - 1.0).abs() {
            off if off < 1e-9 => quat,
            off if off < 0.5 => quat / length,
            _ => return None,
        };
        Some(GameObject { id, pos, quat, front: r.byte()? % 4 })
    })?;
    let names = r.list(|r| {
        let length = r.number()? as usize;
        Some(std::str::from_utf8(r.take(length)?).ok()?.to_string())
    })?;

    let mut unknown = UnknownBricks::default();
    let mut bricks = Vec::new();
    for _ in 0..r.number()? {
        let id = BrickId(r.id()?);
        let name = names.get(r.number()? as usize)?;
        let color = ColorId::new(r.byte()?)?;
        let rot = Rot::new(r.byte()?)?;
        let pos = IVec3::new(r.position()?, r.position()?, r.position()?);
        let frame = match r.number()? {
            0 => Frame::World,
            1 => Frame::Studio,
            object => Frame::Object(objects.get(object as usize - 2)?.id),
        };
        let brick = |part| Brick { id, part, color, pos, rot, frame, scenery: None };
        match parts.0.get(name) {
            Some(part) => bricks.push(brick(*part)),
            None => unknown.bricks.push((name.clone(), brick(PartIndex(u16::MAX)))),
        }
    }
    // New bricks must not get the id of an unknown brick.
    let ids = unknown.bricks.iter().map(|(_, brick)| brick.id.0 + 1);
    let next_id = ids.chain(objects.iter().map(|o| o.id.0 + 1)).fold(next_id, u32::max);
    // An object needs a brick in the store. One that has only unknown bricks waits.
    if !unknown.bricks.is_empty() {
        let shown: BTreeSet<Frame> = bricks.iter().map(|brick| brick.frame).collect();
        let hidden: BTreeSet<Frame> = unknown.bricks.iter().map(|(_, b)| b.frame).collect();
        let waits = |o: &GameObject| {
            let frame = Frame::Object(o.id);
            hidden.contains(&frame) && !shown.contains(&frame)
        };
        unknown.objects = objects.iter().filter(|o| waits(o)).copied().collect();
        objects.retain(|o| !waits(o));
    }

    let scenery_removed = r.list(|r| Some(SceneryKey(u64::from_le_bytes(r.array()?))))?;
    let scenery_painted =
        r.list(|r| Some((SceneryKey(u64::from_le_bytes(r.array()?)), ColorId::new(r.byte()?)?)))?;
    let world =
        WorldSnapshot { next_id, bricks, objects, studio_front, scenery_removed, scenery_painted };
    Some((world, unknown))
}

fn read_terrain(r: &mut Reader) -> Option<TerrainEdits> {
    let mut seen = BTreeSet::new();
    let mut total = 0;
    let chunks = r.list(|r| {
        let mut axis = || r.signed().filter(|v| (-CHUNK_LIMIT..=CHUNK_LIMIT).contains(v));
        let chunk = ChunkPos { x: axis()?, z: axis()? };
        if !seen.insert(chunk) {
            return None;
        }
        let mut edits = ChunkEdits { chunk: Some(chunk), ..ChunkEdits::default() };
        let mut end = 0u32;
        loop {
            let length = r.number()?;
            if length == 0 {
                return Some(edits);
            }
            let start = end.checked_add(r.number()?)?;
            end = start.checked_add(length).filter(|end| *end <= CELLS_IN_CHUNK)?;
            total += length as usize;
            if total > TERRAIN_CELL_LIMIT {
                return None;
            }
            let value = BlockValue(r.byte()?);
            // Only values that `BlockValue::new` makes, or an empty cell.
            if !value.is_empty() && BlockValue::new(value.color()?, value.is_tile()) != value {
                return None;
            }
            edits.indices.extend(start..end);
            edits.values.resize(edits.indices.len(), value.0);
        }
    })?;
    Some(TerrainEdits { chunks })
}

/// The bytes that are not read. Each method returns `None` if the data is not correct.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(head)
    }

    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }

    fn byte(&mut self) -> Option<u8> {
        self.array::<1>().map(|[byte]| byte)
    }

    fn number(&mut self) -> Option<u32> {
        let mut value = 0u64;
        for shift in (0..35).step_by(7) {
            let byte = self.byte()?;
            value |= u64::from(byte & 0x7F) << shift;
            if byte & 0x80 == 0 {
                return value.try_into().ok();
            }
        }
        None
    }

    fn id(&mut self) -> Option<u32> {
        self.number().filter(|id| *id < ID_LIMIT)
    }

    fn signed(&mut self) -> Option<i32> {
        self.number().map(|n| (n >> 1) as i32 ^ -((n & 1) as i32))
    }

    fn position(&mut self) -> Option<i32> {
        self.signed().filter(|v| (-POSITION_LIMIT..=POSITION_LIMIT).contains(v))
    }

    fn float(&mut self) -> Option<f64> {
        self.array().map(f64::from_le_bytes).filter(|value| value.is_finite())
    }

    fn point(&mut self) -> Option<DVec3> {
        let point = DVec3::new(self.float()?, self.float()?, self.float()?);
        (point.abs().max_element() <= f64::from(POSITION_LIMIT)).then_some(point)
    }

    fn pose(&mut self) -> Option<CameraPose> {
        Some(CameraPose { pos: self.point()?, yaw: self.float()?, pitch: self.float()? })
    }

    /// A count and that many items. The count can be wrong, so it reserves no memory.
    fn list<T>(&mut self, mut item: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        let count = self.number()?;
        let mut items = Vec::new();
        for _ in 0..count {
            items.push(item(self)?);
        }
        Some(items)
    }
}

/// CRC-32 as in zip and PNG files.
fn crc32(bytes: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut table = [0; 256];
        let mut i = 0;
        while i < 256 {
            let mut value = i as u32;
            let mut bit = 0;
            while bit < 8 {
                value = (value >> 1) ^ if value & 1 == 1 { 0xEDB8_8320 } else { 0 };
                bit += 1;
            }
            table[i] = value;
            i += 1;
        }
        table
    };
    !bytes
        .iter()
        .fold(!0, |crc, byte| (crc >> 8) ^ TABLE[((crc ^ u32::from(*byte)) & 0xFF) as usize])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{house, pose};
    use brick_fixtures::fixture_pack;

    fn read(file: &[u8], pack: &BrickPack) -> Result<(WorldSave, UnknownBricks), FormatError> {
        decode(file, &PartIds::new(pack))
    }

    /// The file with a correct check value for its body.
    fn seal(mut file: Vec<u8>) -> Vec<u8> {
        let check = crc32(&file[HEADER_BYTES..]).to_le_bytes();
        file[6..HEADER_BYTES].copy_from_slice(&check);
        file
    }

    #[test]
    fn sav_02_and_g_06_the_file_keeps_all_data_of_a_world() {
        let pack = fixture_pack();
        let save = house(&pack);
        assert!(!save.world.objects.is_empty() && !save.world.scenery_painted.is_empty());
        let file = encode(&save, &UnknownBricks::default(), &pack);
        assert_eq!(read(&file, &pack), Ok((save, UnknownBricks::default())));
    }

    #[test]
    fn crc32_has_the_standard_check_value() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    /// Files of players have this layout. If this test fails, the layout changed:
    /// increase `SAVE_VERSION` and keep the reader of version 1.
    #[test]
    fn the_layout_of_version_1_does_not_change() {
        let pack = fixture_pack();
        let file = include_bytes!("../testdata/v1.bin");
        assert_eq!(read(file, &pack), Ok((house(&pack), UnknownBricks::default())));
        if SAVE_VERSION == 1 {
            assert_eq!(encode(&house(&pack), &UnknownBricks::default(), &pack), file);
        }
    }

    #[test]
    fn b_06_a_file_that_is_not_correct_gives_an_error_and_no_world() {
        let pack = fixture_pack();
        let file = encode(&house(&pack), &UnknownBricks::default(), &pack);
        assert_eq!(read(b"", &pack), Err(FormatError::NotAWorld));
        assert_eq!(read(b"PK\x03\x04 a zip file", &pack), Err(FormatError::NotAWorld));
        let mut newer = file.clone();
        newer[4..6].copy_from_slice(&(SAVE_VERSION + 1).to_le_bytes());
        assert_eq!(read(&newer, &pack), Err(FormatError::Newer));
        for end in 4..file.len() {
            assert_eq!(read(&file[..end], &pack), Err(FormatError::Damaged), "cut at {end}");
        }
        for at in HEADER_BYTES..file.len() {
            let mut changed = file.clone();
            changed[at] ^= 0x40;
            assert_eq!(read(&changed, &pack), Err(FormatError::Damaged), "changed at {at}");
            // Also with a correct check value, wrong data gives no panic, and what the
            // reader accepts is consistent.
            for value in [0, 1, 0x7F, 0xFF] {
                changed[at] = value;
                if let Ok((save, _)) = read(&seal(changed.clone()), &pack) {
                    assert_eq!(World::new().load(&save.world), Ok(()));
                }
            }
        }
    }

    #[test]
    fn gen_02_bricks_that_the_pack_does_not_have_stay_in_the_file() {
        let full = fixture_pack();
        let save = house(&full);
        let file = encode(&save, &UnknownBricks::default(), &full);

        // A pack without bricks: the store gets nothing, and the file loses nothing.
        let empty = BrickPack::default();
        let (seen, unknown) = read(&file, &empty).unwrap();
        assert_eq!((seen.world.bricks.len(), seen.world.objects.len()), (0, 0));
        assert_eq!(unknown.bricks.len(), save.world.bricks.len());
        assert_eq!(unknown.objects, save.world.objects);
        let again = encode(&seen, &unknown, &empty);
        assert_eq!(read(&again, &full), Ok((save.clone(), UnknownBricks::default())));

        // The player deletes the object: its unknown bricks go away with it.
        let in_objects =
            save.world.bricks.iter().filter(|b| matches!(b.frame, Frame::Object(_))).count();
        let deleted = UnknownBricks { objects: Vec::new(), ..unknown };
        let (rest, _) = read(&encode(&seen, &deleted, &empty), &full).unwrap();
        assert_eq!(rest.world.bricks.len(), save.world.bricks.len() - in_objects);
    }

    #[test]
    fn b_06_a_small_file_cannot_fill_the_memory() {
        let pack = BrickPack::default();
        let mut save = house(&fixture_pack());
        save.world = WorldSnapshot { next_id: 1, ..WorldSnapshot::default() };
        save.terrain.chunks.clear();
        let mut file = encode(&save, &UnknownBricks::default(), &pack);
        // Replace the empty terrain list with many full chunks.
        file.pop();
        let mut terrain = Writer(Vec::new());
        terrain.number(1000);
        for x in 0..1000 {
            terrain.signed(x);
            terrain.signed(0);
            terrain.number(CELLS_IN_CHUNK);
            terrain.number(0);
            terrain.byte(1);
            terrain.number(0);
        }
        file.extend(terrain.0);
        assert_eq!(read(&seal(file), &pack), Err(FormatError::Damaged));
    }

    #[test]
    fn a_large_terrain_change_makes_a_small_file() {
        let pack = BrickPack::default();
        let value = BlockValue::new(ColorId::RED, false).0;
        let cells = 80_000;
        let chunk = ChunkEdits {
            chunk: Some(ChunkPos { x: -3, z: 2 }),
            indices: (5000..5000 + cells).collect(),
            values: vec![value; cells as usize],
        };
        let save = WorldSave {
            seed: 1,
            terrain: TerrainEdits { chunks: vec![chunk] },
            world: WorldSnapshot { next_id: 1, ..WorldSnapshot::default() },
            camera_world: pose(1.0),
            camera_studio: pose(2.0),
            in_studio: false,
        };
        let file = encode(&save, &UnknownBricks::default(), &pack);
        assert!(file.len() < 150, "{} bytes", file.len());
        assert_eq!(read(&file, &pack).unwrap().0, save);
    }
}
