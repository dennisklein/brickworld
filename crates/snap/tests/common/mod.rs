//! A small world for the tests of the snap engine: fixture bricks on a flat terrain.
#![allow(dead_code)]

use brick_core::colors::ColorId;
use brick_core::glam::{DVec3, IVec3};
use brick_core::math::Ray;
use brick_core::pack::{BrickPack, PartIndex};
use brick_core::rot::Rot;
use brick_core::snap::{BrickHit, SnapSpace, SnapStatus};
use brick_core::snap::{SnapContext, SnapEngine, SnapMode, SnapPose, SnapRequest, SnapResult};
use brick_core::terrain::{BlockEdit, BlockValue, Cell, Terrain, TerrainChangeReason};
use brick_core::units::PLATE;
use brick_core::world::{Brick, BrickInit, Frame, World};
use brick_fixtures::{FlatTerrain, fixture_pack};

/// The height of the top of the flat ground. A stud of the ground is at
/// (20 i + 10, GROUND, 20 k + 10).
pub const GROUND: i32 = FlatTerrain::GROUND * PLATE;

/// A ray from one point to a different point.
pub fn ray(from: impl Into<DVec3>, to: impl Into<DVec3>) -> Ray {
    let (from, to) = (from.into(), to.into());
    Ray { origin: from, dir: (to - from).normalize() }
}

/// A ray that comes down at an angle and goes through `to`.
pub fn down_to(to: impl Into<DVec3>) -> Ray {
    let to = to.into();
    ray(to + DVec3::new(35.0, 240.0, 55.0), to)
}

/// A ray that goes through `to` after this number of studs, for manual snap.
pub fn at_distance(to: impl Into<DVec3>, studs: f64) -> Ray {
    let to = to.into();
    let dir = DVec3::new(-0.3, -0.5, -0.8).normalize();
    Ray { origin: to - dir * studs * 20.0, dir }
}

pub fn v(x: i32, y: i32, z: i32) -> IVec3 {
    IVec3::new(x, y, z)
}

pub fn rot(index: u8) -> Rot {
    Rot::new(index).unwrap()
}

pub struct Bench {
    pub world: World,
    pub pack: BrickPack,
    pub terrain: FlatTerrain,
    pub snap: Box<dyn SnapEngine>,
}

impl Default for Bench {
    fn default() -> Self {
        Self::new()
    }
}

impl Bench {
    pub fn new() -> Self {
        Self {
            world: World::new(),
            pack: fixture_pack(),
            terrain: FlatTerrain::new(1),
            snap: brick_snap::create_snap(),
        }
    }

    /// The fixture brick with this short name, for example "brick-2x4".
    pub fn part(&self, name: &str) -> PartIndex {
        self.pack.find(&format!("fixture:{name}")).unwrap_or_else(|| panic!("no brick {name}"))
    }

    /// Adds a brick to the world without a question to the engine.
    pub fn put(&mut self, name: &str, pos: IVec3, rot: Rot, frame: Frame) -> Brick {
        let init = BrickInit { part: self.part(name), color: ColorId::RED, pos, rot, frame };
        self.world.add_brick(init).unwrap()
    }

    /// Adds an upright brick to the world frame.
    pub fn put_world(&mut self, name: &str, pos: IVec3) -> Brick {
        self.put(name, pos, Rot::IDENTITY, Frame::World)
    }

    /// Changes terrain cells.
    pub fn set_cells(&mut self, cells: impl IntoIterator<Item = Cell>, value: BlockValue) {
        let edits: Vec<BlockEdit> =
            cells.into_iter().map(|cell| BlockEdit { cell, value }).collect();
        self.terrain.set_blocks(&edits, TerrainChangeReason::Place);
    }

    pub fn request(&self, name: &str, rot: Rot, ray: Ray) -> SnapRequest {
        SnapRequest {
            part: self.part(name),
            rot,
            ray,
            mode: SnapMode::Auto,
            space: SnapSpace::World,
            previous: None,
        }
    }

    pub fn solve(&mut self, request: &SnapRequest) -> SnapResult {
        let ctx = SnapContext { world: &self.world, pack: &self.pack, terrain: &self.terrain };
        self.snap.solve(&ctx, request)
    }

    /// Automatic snap in the world with an upright brick.
    pub fn auto(&mut self, name: &str, ray: Ray) -> SnapResult {
        let request = self.request(name, Rot::IDENTITY, ray);
        self.solve(&request)
    }

    /// Manual snap in the world.
    pub fn manual(&mut self, name: &str, rot: Rot, ray: Ray, studs: f64) -> SnapResult {
        let mode = SnapMode::Manual { distance_studs: studs };
        let request = SnapRequest { mode, ..self.request(name, rot, ray) };
        self.solve(&request)
    }

    /// Does what a click of the Brick tool does: adds the brick at the pose.
    pub fn place(&mut self, name: &str, result: &SnapResult) -> Brick {
        assert_eq!(result.status, SnapStatus::Ok, "a click needs a green ghost");
        let SnapPose { frame, pos, rot } = result.pose;
        self.put(name, pos, rot, frame)
    }

    pub fn raycast(&mut self, ray: &Ray, max: f64, space: SnapSpace) -> Option<BrickHit> {
        let ctx = SnapContext { world: &self.world, pack: &self.pack, terrain: &self.terrain };
        self.snap.raycast(&ctx, ray, max, space)
    }

    pub fn box_hits_brick(&mut self, min: IVec3, max: IVec3) -> bool {
        let ctx = SnapContext { world: &self.world, pack: &self.pack, terrain: &self.terrain };
        self.snap.box_hits_brick(&ctx, &brick_core::math::Aabb::from_ints(min, max))
    }
}

/// Status, position and contacts of a result, for a short `assert_eq!`.
pub fn brief(result: &SnapResult) -> (SnapStatus, IVec3, u32) {
    (result.status, result.pose.pos, result.contacts)
}
