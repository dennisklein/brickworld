//! The snap contract. The `brick-snap` crate implements it.
//!
//! The snap engine owns all questions about connections and collisions of bricks:
//! where a held brick goes, what a ray hits, and if a box is free.
//! `docs/snap-notes.html` lists what applies from the article "How brick editors snap".

use crate::math::{Aabb, Ray};
use crate::pack::{BrickPack, PartIndex};
use crate::rot::Rot;
use crate::terrain::{Terrain, TerrainHit};
use crate::world::{Brick, Frame, World};
use glam::{DVec3, IVec3};

/// Which bricks a question is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnapSpace {
    /// Terrain, world bricks and objects.
    World,
    /// Only the studio build.
    Studio,
}

/// SNP-09 automatic, SNP-10 manual with a distance from the camera.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum SnapMode {
    /// The brick goes to the best connection near the surface that the player points at.
    #[default]
    Auto,
    /// The brick goes to the connection nearest to this distance from the camera.
    Manual {
        /// 0.5 to 64 studs.
        distance_studs: f64,
    },
}

/// The pose of a brick in a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SnapPose {
    /// The frame that the brick joins.
    pub frame: Frame,
    /// Position in the frame.
    pub pos: IVec3,
    /// Direction in the frame.
    pub rot: Rot,
}

/// The question of the Brick tool, one time in each frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapRequest {
    /// The held brick.
    pub part: PartIndex,
    /// The direction that the player gave the held brick. The engine never changes it
    /// (SNP-01). It is relative to the frame that the brick joins, so the 90 degree
    /// steps follow an object at any angle (C-03).
    pub rot: Rot,
    /// The ray from the camera through the crosshair.
    pub ray: Ray,
    /// Automatic or manual.
    pub mode: SnapMode,
    /// World or studio.
    pub space: SnapSpace,
    /// The result of the frame before. The engine prefers it, so the ghost does not
    /// jump (SNP-09).
    pub previous: Option<SnapPose>,
}

/// If the held brick can go to the pose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnapStatus {
    /// The ghost is green. A click places the brick.
    Ok,
    /// A brick or a block is in the way. Label "Blocked" (PRT-03).
    Blocked,
    /// Nothing to connect to. Label "No connection" (C-06, PRT-04).
    NoConnection,
    /// The target is too far away (G-13).
    OutOfReach,
}

/// The answer of the engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SnapResult {
    /// If a click places the brick.
    pub status: SnapStatus,
    /// Where the ghost shows, also when the status is not `Ok`.
    pub pose: SnapPose,
    /// The number of connector pairs that hold the brick. 0 for a free first brick.
    pub contacts: u32,
}

/// A brick that a ray hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BrickHit {
    /// The brick.
    pub brick: Brick,
    /// The hit point, in the space of the ray.
    pub point: DVec3,
    /// The direction out of the surface, in the space of the ray.
    pub normal: DVec3,
    /// Distance from the ray origin in LDU.
    pub distance: f64,
}

/// The data that the engine reads. The caller makes it for each call.
#[derive(Clone, Copy)]
pub struct SnapContext<'a> {
    /// Bricks and objects.
    pub world: &'a World,
    /// Shapes and connectors.
    pub pack: &'a BrickPack,
    /// Terrain blocks.
    pub terrain: &'a dyn Terrain,
}

/// Connections and collisions of bricks.
///
/// The engine keeps an index of the bricks. Each method first reads the new events
/// of the world (see [`World::events_since`]), so its answers are always current.
pub trait SnapEngine {
    /// Reads the new events of the world. The game loop calls it each frame.
    fn sync(&mut self, ctx: &SnapContext);
    /// Finds the pose of the held brick. It always gives a pose for the ghost.
    /// In an empty studio the first brick is free (OBJ-05): the status is `Ok` and the
    /// pose is on the floor (y = 0) or at the manual distance.
    fn solve(&mut self, ctx: &SnapContext, request: &SnapRequest) -> SnapResult;
    /// The first brick that the ray hits within `max_distance` LDU.
    fn raycast(
        &mut self,
        ctx: &SnapContext,
        ray: &Ray,
        max_distance: f64,
        space: SnapSpace,
    ) -> Option<BrickHit>;
    /// True when the box overlaps a brick of the world frame. A terrain fill goes
    /// around such bricks (G-02). Bricks of objects do not count.
    fn box_hits_brick(&mut self, ctx: &SnapContext, bounds: &Aabb) -> bool;
}

/// What the crosshair points at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AimHit {
    /// A terrain block.
    Terrain(TerrainHit),
    /// A brick.
    Brick(BrickHit),
}

impl AimHit {
    /// Distance from the ray origin in LDU.
    pub fn distance(&self) -> f64 {
        match self {
            AimHit::Terrain(hit) => hit.distance,
            AimHit::Brick(hit) => hit.distance,
        }
    }

    /// The nearer one of a terrain hit and a brick hit.
    pub fn nearest(terrain: Option<TerrainHit>, brick: Option<BrickHit>) -> Option<AimHit> {
        match (terrain, brick) {
            (Some(t), Some(b)) if b.distance < t.distance => Some(AimHit::Brick(b)),
            (Some(t), _) => Some(AimHit::Terrain(t)),
            (None, b) => b.map(AimHit::Brick),
        }
    }
}
