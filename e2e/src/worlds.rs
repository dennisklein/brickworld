//! World files for tests: many bricks, a large object, a large studio build.
//!
//! The button "Open world" reads these files (B-06), so a test gets a large world
//! without thousands of clicks. `cargo run --package e2e --bin make-world` writes one
//! to a file, to try it by hand.

use brick_core::camera::CameraPose;
use brick_core::colors::ColorId;
use brick_core::glam::{DQuat, DVec3, IVec3};
use brick_core::pack::{BrickPack, ConnectorKind};
use brick_core::rot::{Axis, Rot};
use brick_core::save::WorldSave;
use brick_core::terrain::TerrainEdits;
use brick_core::units::{BRICK, PLATE, STUD};
use brick_core::world::{Brick, BrickId, Frame, GameObject, ObjectId, WorldSnapshot};
use std::path::Path;

/// The seed of the test worlds, so each run has the same landscape.
pub const SEED: u32 = 20_261_228;
/// The bricks of the test worlds start this many plates above the start point of
/// the world, which is above the ground there.
const ABOVE_START_PLATES: i32 = 12;
/// The distance between the towers of [`town`] in studs. The largest brick is 9 long.
const TOWER_PITCH_STUDS: i32 = 10;
/// The number of bricks in one tower of [`town`].
const TOWER_BRICKS: usize = 10;

/// The brick pack of the repository (`web/pack/`), as the page loads it.
pub fn pack() -> BrickPack {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../web/pack");
    let read = |name: &str| std::fs::read(folder.join(name)).expect("a file of the brick pack");
    brick_pack::format::decode(&read("pack.json"), &read("connections.json"), &read("geometry.bin"))
        .expect("the brick pack of the repository is correct")
}

/// The height in LDU where the bricks of the test worlds start: above the ground at
/// the start point of the world with the seed [`SEED`].
fn base() -> i32 {
    let start = brick_terrain::create_terrain(SEED).start_point();
    start.y.round() as i32 + ABOVE_START_PLATES * PLATE
}

fn pose(pos: DVec3, yaw: f64, pitch: f64) -> CameraPose {
    CameraPose { pos, yaw, pitch }
}

fn save(world: WorldSnapshot, camera_world: CameraPose, in_studio: bool) -> WorldSave {
    let camera_studio = pose(DVec3::new(0.0, 300.0, 600.0), 0.0, -0.4);
    WorldSave {
        seed: SEED,
        terrain: TerrainEdits::default(),
        world,
        camera_world,
        camera_studio,
        in_studio,
    }
}

/// The colors in their order, so that one brick of 11 is transparent (COL-02).
fn color(n: usize) -> ColorId {
    ColorId::new((n % 11) as u8).expect("the game has 11 colors")
}

/// A world with `count` bricks in towers on a square, as a player sees a large
/// building site (G-22). Two of three bricks are basic bricks and plates. The other
/// bricks are all shapes of the catalog in turn. The camera looks at the towers from
/// a corner, so all of them are in the view at render distance 8.
pub fn town(pack: &BrickPack, count: usize) -> WorldSave {
    let parts: Vec<_> = pack.parts().collect();
    let towers = count.div_ceil(TOWER_BRICKS);
    let side = (towers as f64).sqrt().ceil() as i32;
    let pitch = TOWER_PITCH_STUDS * STUD;
    let base = base();
    let mut bricks = Vec::with_capacity(count);
    let mut top = base;
    for n in 0..count {
        let tower = (n / TOWER_BRICKS) as i32;
        if n % TOWER_BRICKS == 0 {
            top = base;
        }
        // The first 24 bricks of the catalog are the basic bricks and plates (G-18).
        let part = if n % 3 == 2 { parts[(n / 3) % parts.len()] } else { parts[n % 24] };
        top += (pack.brick(part).size.height * PLATE as f32).round() as i32;
        let x = (tower % side - side / 2) * pitch;
        let z = -(tower / side) * pitch - 20 * STUD;
        let rot = Rot::about(Axis::PY, (n % 4) as i32);
        let (id, pos) = (BrickId(n as u32 + 1), IVec3::new(x, top, z));
        bricks.push(Brick {
            id,
            part,
            color: color(n),
            pos,
            rot,
            frame: Frame::World,
            scenery: None,
        });
    }
    let world = WorldSnapshot { next_id: count as u32 + 1, bricks, ..WorldSnapshot::default() };
    let height = f64::from(base + 12 * BRICK);
    let camera = pose(DVec3::new(0.0, height, 0.0), 0.0, -0.25);
    save(world, camera, false)
}

/// A world with each brick of the catalog one time, in rows of 10 in front of the
/// start point, each brick in a different color (CAT-02, G-18). The bricks stand on
/// the studs of a floor of gray plates 6 x 6.
pub fn catalog(pack: &BrickPack) -> WorldSave {
    let top = base();
    let pitch = TOWER_PITCH_STUDS * STUD;
    let rows = pack.bricks().len().div_ceil(10) as i32;
    let mut bricks = Vec::new();
    let mut add = |part, color, pos| {
        let id = BrickId(bricks.len() as u32 + 1);
        bricks.push(Brick {
            id,
            part,
            color,
            pos,
            rot: Rot::IDENTITY,
            frame: Frame::World,
            scenery: None,
        });
    };
    // The floor. A plate 6 x 6 has its studs at 20 n + 10 around its origin.
    let plate = pack.find("3958").expect("the pack has the plate 6 x 6");
    let width = 6 * STUD;
    for x in -9..9 {
        for z in -(rows * pitch / width + 3)..0 {
            add(
                plate,
                ColorId::GRAY,
                IVec3::new(x * width + width / 2, top, z * width - width / 2),
            );
        }
    }
    for (n, part) in pack.parts().enumerate() {
        let def = pack.brick(part);
        let (column, row) = ((n % 10) as i32, (n / 10) as i32);
        let (x, z) = ((column - 5) * pitch + pitch / 2, -(row + 2) * pitch);
        // A socket of the underside goes on a stud of the floor. A tube goes between four studs.
        let below = |kind| def.connectors.iter().find(move |c| c.kind == kind && c.dir == Axis::NY);
        let socket = below(ConnectorKind::Socket).map(|c| (c.pos, STUD / 2));
        let hole = socket.or(below(ConnectorKind::Tube).map(|c| (c.pos, 0)));
        let (shift_x, shift_z) = hole.map_or((0, 0), |(hole, on)| {
            ((x + hole.x - on).rem_euclid(STUD), (z + hole.z - on).rem_euclid(STUD))
        });
        let y = top - def.bounds.min.y.round() as i32;
        add(part, color(n), IVec3::new(x - shift_x, y, z - shift_z));
    }
    let next_id = bricks.len() as u32 + 1;
    let world = WorldSnapshot { next_id, bricks, ..WorldSnapshot::default() };
    let camera = pose(DVec3::new(0.0, f64::from(top + 10 * BRICK), 0.0), 0.0, -0.45);
    save(world, camera, false)
}

/// A flat ship of `count` bricks 2 x 4 in the given frame, 16 bricks wide, with its
/// first brick at the origin of the frame. Each brick covers half of two bricks
/// below it, as in a wall.
fn ship(pack: &BrickPack, count: usize, frame: Frame, first_id: u32) -> Vec<Brick> {
    let part = pack.find("3001").expect("the pack has the brick 2 x 4");
    let brick = |n: usize| {
        let (column, row, layer) = ((n % 16) as i32, (n / 16 % 8) as i32, (n / 128) as i32);
        let shift = layer % 2 * 2 * STUD;
        let pos = IVec3::new(column * 4 * STUD + shift, (layer + 1) * BRICK, row * 2 * STUD);
        let id = BrickId(first_id + n as u32);
        Brick { id, part, color: color(n / 16), pos, rot: Rot::IDENTITY, frame, scenery: None }
    };
    (0..count).map(brick).collect()
}

/// A world with one object of `count` bricks in front of the start point, at the
/// crosshair of the camera (OBJ-01, REM-01).
pub fn large_object(pack: &BrickPack, count: usize) -> WorldSave {
    let id = ObjectId(count as u32 + 1);
    let bricks = ship(pack, count, Frame::Object(id), 1);
    let height = f64::from(base());
    let object = GameObject {
        id,
        pos: DVec3::new(-32.0 * f64::from(STUD), height, -70.0 * f64::from(STUD)),
        quat: DQuat::IDENTITY,
        front: 0,
    };
    let world = WorldSnapshot {
        next_id: count as u32 + 2,
        bricks,
        objects: vec![object],
        ..WorldSnapshot::default()
    };
    let camera = pose(DVec3::new(0.0, height + f64::from(2 * BRICK), 0.0), 0.0, 0.0);
    save(world, camera, false)
}

/// A world whose studio has a build of `count` bricks, with the player in the studio
/// (OBJ-09, G-09).
pub fn large_studio_build(pack: &BrickPack, count: usize) -> WorldSave {
    let bricks = ship(pack, count, Frame::Studio, 1);
    let world = WorldSnapshot { next_id: count as u32 + 1, bricks, ..WorldSnapshot::default() };
    let height = f64::from(base());
    save(world, pose(DVec3::new(0.0, height, 0.0), 0.0, 0.0), true)
}

/// The bytes of `save.bin` for a world.
pub fn file(pack: &BrickPack, world: &WorldSave) -> Vec<u8> {
    brick_save::world_file(world, pack)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_game_reads_each_test_world_again() {
        let pack = pack();
        let worlds = [
            town(&pack, 5000),
            catalog(&pack),
            large_object(&pack, 600),
            large_studio_build(&pack, 300),
        ];
        for world in worlds {
            let read = brick_save::read_world_file(&file(&pack, &world), &pack);
            assert_eq!(read.as_ref(), Some(&world));
        }
        assert_eq!(town(&pack, 5000).world.bricks.len(), 5000);
        let object = large_object(&pack, 600).world;
        assert!(
            object.bricks.iter().all(|brick| brick.frame == Frame::Object(object.objects[0].id))
        );
    }
}
