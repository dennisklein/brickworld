//! Generated scenery: trees and plants in small groups (WLD-04, G-20).
//!
//! The scenery of a chunk depends only on the seed and on the generated ground, not on
//! the changes of the player. So each brick has the same key each time its chunk loads,
//! and the world store knows which ones the player deleted or painted (WLD-05).

use crate::generate::{Generator, HeightTile, TILE_WIDTH, mix};
use brick_core::colors::ColorId;
use brick_core::glam::IVec3;
use brick_core::math::Aabb;
use brick_core::pack::{BrickPack, ConnectorKind, PartIndex};
use brick_core::rot::{Axis, Rot, brick_point_to_frame};
use brick_core::terrain::{CELL_SIZE, ChunkPos, cell_of_point, cell_stud};
use brick_core::units::CHUNK_STUDS;
use brick_core::world::SceneryKey;

/// G-20: the area around the origin without scenery, in studs.
pub const FREE_START_STUDS: i32 = 40;
/// The largest distance of a brick from the center of its group, in studs.
const GROUP_RADIUS: i32 = 7;
/// How many places the generator tries for one brick.
const TRIES: u32 = 6;
/// A collision box can go this far into a cell and not fill it, in LDU.
pub const SLACK: f64 = 1.0;
/// Each group has this number of keys, more than it has bricks.
const GROUP_KEYS: i32 = 16;

/// Indices of the palette: mostly Green, and some Grass green.
const TREE_COLORS: &[u8] = &[2, 2, 7];
/// Red, Yellow, White and Blue.
const FLOWER_COLORS: &[u8] = &[0, 3, 4, 1];
/// Trans Neon Orange, Blue and White.
const CRYSTAL_COLORS: &[u8] = &[10, 1, 4];
/// The LDraw parts that are scenery, how frequent each one is, and its colors. Save files
/// have keys of bricks that come from this list, so do not change it.
const PLANTS: [(&str, u32, &[u8]); 6] = [
    ("3470", 5, TREE_COLORS),     // Tree, oval
    ("2435", 6, TREE_COLORS),     // Pine tree, small
    ("6064", 4, TREE_COLORS),     // Bush
    ("24866", 3, FLOWER_COLORS),  // Flower with 5 petals
    ("6255", 3, TREE_COLORS),     // Plant with 3 leaves
    ("30385", 1, CRYSTAL_COLORS), // Crystal
];

/// A brick that the generator can use as scenery.
pub struct Plant {
    part: PartIndex,
    /// The lowest holes that must be on studs, in brick space.
    sockets: Vec<IVec3>,
    collision: Vec<Aabb>,
}

/// The bricks of [`PLANTS`] in the pack. `None` for a part that the pack does not have:
/// the game never shows a different brick for it (GEN-02).
pub fn plants(pack: &BrickPack) -> Vec<Option<Plant>> {
    let find = |&(id, ..): &(&str, u32, &[u8])| {
        let part = pack.find(id)?;
        let def = pack.brick(part);
        let below = def.connectors.iter();
        let below = below.filter(|c| c.kind == ConnectorKind::Socket && c.dir == Axis::NY);
        let lowest = below.clone().map(|c| c.pos.y).min()?;
        let all: Vec<IVec3> = below.map(|c| c.pos).filter(|pos| pos.y == lowest).collect();
        // The hole of an underside tube is between the studs. Only a 1 x 1 brick, which
        // has no other hole, goes on a stud with it (SNP-05).
        let tubes = def.connectors.iter().filter(|c| c.kind == ConnectorKind::Tube);
        let tubes: Vec<IVec3> = tubes.map(|c| c.pos).collect();
        let mut sockets = all.clone();
        sockets.retain(|hole| !tubes.contains(hole));
        if sockets.is_empty() {
            sockets = all;
        }
        Some(Plant { part, sockets, collision: def.collision.clone() })
    };
    PLANTS.iter().map(find).collect()
}

/// One generated brick.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneryBrick {
    /// The same each time the chunk loads.
    pub key: SceneryKey,
    /// Which brick.
    pub part: PartIndex,
    /// Its color.
    pub color: ColorId,
    /// Its position in the world.
    pub pos: IVec3,
    /// Its direction.
    pub rot: Rot,
    /// Its collision boxes in the world.
    pub boxes: Vec<Aabb>,
}

/// Random numbers.
struct Random(u64);

impl Random {
    /// A number from 0 to `count - 1`.
    fn below(&mut self, count: u32) -> u32 {
        self.0 = mix(self.0);
        ((self.0 >> 32) % u64::from(count)) as u32
    }

    fn between(&mut self, min: i32, max: i32) -> i32 {
        min + self.below((max - min + 1) as u32) as i32
    }
}

/// The scenery of a chunk. All bricks are fully above the ground of this chunk, and they
/// do not touch each other.
///
/// Save files have the keys of deleted and painted bricks. So a key belongs to a planned
/// brick, with its own random numbers. A brick that finds no place, or a part that the
/// pack does not have, changes no other key.
pub fn scenery(
    generator: &Generator,
    chunk: ChunkPos,
    heights: &HeightTile,
    plants: &[Option<Plant>],
) -> Vec<SceneryBrick> {
    let mut found: Vec<SceneryBrick> = Vec::new();
    let mut random = Random(generator.hash(20, chunk.x, 0, chunk.z));
    // On average 1 group, with 3 bricks: one brick for each 20 x 20 studs.
    let groups = [0, 1, 1, 1, 2][random.below(5) as usize];
    for group in 0..groups {
        let mut random = Random(generator.hash(21, chunk.x, group, chunk.z));
        let center = IVec3::new(random.between(4, 27), 0, random.between(4, 27));
        for item in 0..random.between(2, 4) {
            let number = group * GROUP_KEYS + item;
            let mut random = Random(generator.hash(22, chunk.x, number, chunk.z));
            let (index, color) = pick(&mut random);
            let Some(plant) = &plants[index] else { continue };
            let place = (0..TRIES).find_map(|_| {
                let rot = Rot::about(Axis::PY, random.between(0, 3));
                let x = random.between(-GROUP_RADIUS, GROUP_RADIUS);
                let z = random.between(-GROUP_RADIUS, GROUP_RADIUS);
                let (pos, boxes) = place(plant, rot, chunk, center + IVec3::new(x, 0, z), heights)?;
                let mut taken = found.iter().flat_map(|brick| &brick.boxes);
                let is_free = !taken.any(|old| boxes.iter().any(|new| old.overlaps(new)));
                is_free.then_some((pos, rot, boxes))
            });
            if let Some((pos, rot, boxes)) = place {
                let key = key(chunk, number);
                found.push(SceneryBrick { key, part: plant.part, color, pos, rot, boxes });
            }
        }
    }
    found
}

/// Selects an index of [`PLANTS`] and a color.
fn pick(random: &mut Random) -> (usize, ColorId) {
    let mut number = random.below(PLANTS.iter().map(|(_, weight, _)| weight).sum());
    let color = random.below(u32::MAX);
    for (index, (_, weight, colors)) in PLANTS.iter().enumerate() {
        if number < *weight {
            let color = colors[color as usize % colors.len()];
            return (index, ColorId::new(color).expect("a color of the palette"));
        }
        number -= weight;
    }
    unreachable!("the number is smaller than the sum of the weights")
}

/// 28 bits for each coordinate of the chunk and 8 bits for the number in the chunk.
fn key(chunk: ChunkPos, number: i32) -> SceneryKey {
    let bits = |v: i32| u64::from(v as u32 & 0x0FFF_FFFF);
    SceneryKey(bits(chunk.x) << 36 | bits(chunk.z) << 8 | number as u64)
}

/// Puts a plant on the ground, with one of its holes on the stud of this column (local
/// coordinates). Each hole must have a stud, and no part may go into the ground, out of
/// the chunk or into the start area.
fn place(
    plant: &Plant,
    rot: Rot,
    chunk: ChunkPos,
    column: IVec3,
    heights: &HeightTile,
) -> Option<(IVec3, Vec<Aabb>)> {
    let corner = chunk.cell(0);
    let inside =
        |cell: IVec3| (0..CHUNK_STUDS).contains(&cell.x) && (0..CHUNK_STUDS).contains(&cell.z);
    // The number of blocks of a column in world coordinates.
    let height = |cell: IVec3| {
        let local = cell - corner;
        let index = (local.z + 1) * TILE_WIDTH as i32 + local.x + 1;
        inside(local).then(|| i32::from(heights[index as usize]))
    };
    let column = corner + column;
    let stud = cell_stud(IVec3::new(column.x, height(column)? - 1, column.z));
    let pos = stud - rot.apply(plant.sockets[0]);
    let on_studs = plant.sockets.iter().all(|&socket| {
        let at = brick_point_to_frame(pos, rot, socket);
        let cell = at.div_euclid(CELL_SIZE);
        height(cell).is_some_and(|height| cell_stud(IVec3::new(cell.x, height - 1, cell.z)) == at)
    });
    if !on_studs {
        return None;
    }
    let mut boxes = Vec::with_capacity(plant.collision.len());
    for shape in &plant.collision {
        let corners = [shape.min, shape.max].map(|p| pos.as_dvec3() + rot.apply_f64(p));
        let world = Aabb::of_points(corners)?;
        let (min, max) = (cell_of_point(world.min + SLACK), cell_of_point(world.max - SLACK));
        for z in min.z..=max.z {
            for x in min.x..=max.x {
                let cell = IVec3::new(x, min.y, z);
                let near_start = x.abs().max(z.abs()) < FREE_START_STUDS;
                if near_start || height(cell).is_none_or(|height| height > min.y) {
                    return None;
                }
            }
        }
        boxes.push(world);
    }
    Some((pos, boxes))
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use brick_core::pack::{BrickDef, BrickFamily, Connector};
    use brick_core::units::{BRICK, HALF_STUD, PLATE, STUD};
    use brick_fixtures::fixture_pack;
    use std::collections::HashSet;

    /// The fixture bricks with three trees (2 x 2 studs at the base, 4 x 4 above) and
    /// three flowers (1 x 1). All have an underside tube, as the LDraw parts have.
    pub fn pack_with_plants() -> BrickPack {
        let mut bricks = fixture_pack().bricks().to_vec();
        let base = bricks[0].clone();
        let below = |kind, x, y, z| Connector { kind, pos: IVec3::new(x, y, z), dir: Axis::NY };
        // The hole of the center tube is between the four studs below a tree, and on the
        // stud below a flower.
        let tube = |y| [below(ConnectorKind::Socket, 0, y, 0), below(ConnectorKind::Tube, 0, y, 0)];
        let square = |half: i32, low: i32, high: i32| {
            Aabb::from_ints(IVec3::new(-half, low, -half), IVec3::new(half, high, half))
        };
        let n = HALF_STUD;
        let bottom = -4 * BRICK;
        for id in ["3470", "2435", "6064"] {
            bricks.push(BrickDef {
                id: id.into(),
                family: BrickFamily::Decorative,
                collision: vec![
                    square(STUD, bottom, bottom + BRICK),
                    square(2 * STUD, bottom + BRICK, 0),
                ],
                connectors: [(-n, -n), (n, -n), (-n, n), (n, n)]
                    .map(|(x, z)| below(ConnectorKind::Socket, x, bottom, z))
                    .into_iter()
                    .chain(tube(bottom))
                    .collect(),
                ..base.clone()
            });
        }
        for id in ["24866", "6255", "30385"] {
            bricks.push(BrickDef {
                id: id.into(),
                family: BrickFamily::Decorative,
                collision: vec![square(n, -PLATE, 0)],
                connectors: tube(-PLATE).into(),
                ..base.clone()
            });
        }
        BrickPack::new(bricks)
    }

    fn all(seed: u32, chunks: i32) -> Vec<SceneryBrick> {
        all_of(seed, chunks, &pack_with_plants())
    }

    fn all_of(seed: u32, chunks: i32, pack: &BrickPack) -> Vec<SceneryBrick> {
        let generator = Generator::new(seed);
        let plants = plants(pack);
        (0..chunks * chunks)
            .flat_map(|i| {
                let chunk = ChunkPos { x: i % chunks - chunks / 2, z: i / chunks - chunks / 2 };
                scenery(&generator, chunk, &generator.heights(chunk), &plants)
            })
            .collect()
    }

    #[test]
    fn g_20_has_one_brick_for_each_20_x_20_studs_in_groups_and_none_at_the_start() {
        let bricks = all(7, 28);
        let area = (28 * CHUNK_STUDS) * (28 * CHUNK_STUDS);
        let studs = area / bricks.len() as i32;
        assert!((300..=520).contains(&studs), "one brick for {studs} studs");
        let limit = (FREE_START_STUDS * STUD) as f64;
        assert!(bricks.iter().all(|b| b.pos.as_dvec3().with_y(0.0).abs().max_element() > limit));
        // Groups: most bricks have a different one near them.
        let near = |a: &SceneryBrick| {
            bricks.iter().any(|b| {
                a.key != b.key && (a.pos - b.pos).with_y(0).abs().max_element() < 10 * STUD
            })
        };
        let grouped = bricks.iter().filter(|brick| near(brick)).count();
        assert!(grouped * 10 > bricks.len() * 7, "{grouped} of {}", bricks.len());
        // Each key is there one time, and the same world has the same bricks.
        let keys: HashSet<_> = bricks.iter().map(|brick| brick.key).collect();
        assert_eq!(keys.len(), bricks.len());
        assert_eq!(all(7, 28), bricks);
    }

    #[test]
    fn wld_04_stands_with_its_holes_on_studs_of_the_ground() {
        let generator = Generator::new(7);
        let pack = pack_with_plants();
        let bricks = all(7, 24);
        for (id, ..) in PLANTS {
            let part = pack.find(id).unwrap();
            assert!(bricks.iter().any(|brick| brick.part == part), "{id} is in the world");
        }
        for brick in bricks {
            let holes: Vec<IVec3> =
                pack.brick(brick.part).connectors.iter().map(|c| c.pos).collect();
            // A tree has four holes on studs. The hole of its tube is between them.
            let holes = if holes.len() > 2 { &holes[..4] } else { &holes[..1] };
            for hole in holes {
                let stud = brick_point_to_frame(brick.pos, brick.rot, *hole);
                let cell = stud.div_euclid(CELL_SIZE) - IVec3::Y;
                assert_eq!(cell_stud(cell), stud);
                assert_eq!(generator.height(cell.x, cell.z) - 1, cell.y);
            }
        }
    }

    #[test]
    fn wld_05_a_key_keeps_its_brick_after_a_change_of_the_pack() {
        let full = pack_with_plants();
        let small: Vec<_> =
            full.bricks().iter().filter(|brick| brick.id != "3470").cloned().collect();
        let small = BrickPack::new(small);
        let before: Vec<_> =
            all(7, 16).iter().map(|b| (b.key, full.brick(b.part).id.clone(), b.color)).collect();
        let after = all_of(7, 16, &small);
        assert!(after.len() > 100 && after.len() < before.len());
        for brick in &after {
            let Some(old) = before.iter().find(|(key, ..)| *key == brick.key) else {
                // A brick that finds a place only now has a key that was free.
                continue;
            };
            assert_eq!((&old.1, old.2), (&small.brick(brick.part).id, brick.color));
        }
    }

    #[test]
    fn gen_02_a_pack_without_plants_gives_no_scenery() {
        let generator = Generator::new(7);
        let chunk = ChunkPos { x: 5, z: 5 };
        let plants = plants(&fixture_pack());
        assert!(scenery(&generator, chunk, &generator.heights(chunk), &plants).is_empty());
    }
}
