//! Worlds for the tests of this crate.

use brick_core::camera::CameraPose;
use brick_core::colors::ColorId;
use brick_core::glam::{DQuat, DVec3, IVec3};
use brick_core::pack::BrickPack;
use brick_core::rot::Rot;
use brick_core::save::WorldSave;
use brick_core::terrain::{BlockValue, ChunkEdits, ChunkPos, TerrainEdits};
use brick_core::world::{BrickInit, Frame, SceneryKey, World};

/// A camera pose that is different for each number.
pub fn pose(n: f64) -> CameraPose {
    CameraPose { pos: DVec3::new(n, 1000.5, -n), yaw: n / 10.0, pitch: -0.25 }
}

/// A world with each kind of data: bricks in the world, an object at an angle, an open
/// studio build, changed scenery and changed terrain. `testdata/v1.bin` contains it, so
/// it never changes.
pub fn house(pack: &BrickPack) -> WorldSave {
    let mut world = World::new();
    let parts: Vec<_> = pack.parts().take(3).collect();
    let add = |world: &mut World, n: i32, frame| {
        let init = BrickInit {
            part: parts[n as usize % parts.len()],
            color: ColorId::new(n as u8).unwrap(),
            pos: IVec3::new(n * 20 - 70, 800, n * -400),
            rot: Rot::new(n as u8 * 2).unwrap(),
            frame,
        };
        world.add_brick(init).unwrap();
    };
    add(&mut world, 0, Frame::Studio);
    add(&mut world, 1, Frame::Studio);
    world.set_studio_front(3);
    world
        .spawn_studio(DVec3::new(0.25, 900.0, -3.5), DQuat::from_xyzw(0.5, -0.5, 0.5, 0.5))
        .unwrap();
    (2..8).for_each(|n| add(&mut world, n, Frame::World));
    add(&mut world, 9, Frame::Studio);
    world.set_studio_front(1);
    let mut tree = |key| {
        let part = parts[0];
        world.add_scenery(SceneryKey(key), part, ColorId::RED, IVec3::ZERO, Rot::IDENTITY).unwrap()
    };
    let (gone, painted) = (tree(7), tree(u64::MAX));
    world.remove_brick(gone.id).unwrap();
    world.paint_brick(painted.id, ColorId::GRAY).unwrap();

    let red = BlockValue::new(ColorId::RED, false).0;
    let tile = BlockValue::new(ColorId::TRANS_NEON_ORANGE, true).0;
    let far = ChunkEdits {
        chunk: Some(ChunkPos { x: -40, z: 1000 }),
        indices: vec![0, 1, 2, 3, 70, 71, 393_215],
        values: vec![red, red, 0, 0, tile, red, tile],
    };
    let near =
        ChunkEdits { chunk: Some(ChunkPos { x: 0, z: 0 }), indices: vec![500], values: vec![0] };
    WorldSave {
        seed: 0xDEAD_BEEF,
        terrain: TerrainEdits { chunks: vec![far, near] },
        world: world.snapshot(),
        camera_world: pose(12.5),
        camera_studio: pose(-3.0),
        in_studio: true,
    }
}
