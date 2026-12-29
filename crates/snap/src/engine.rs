//! The engine: it keeps one index for each frame, reads the changes of the world, and
//! answers the questions about rays and boxes. `solve.rs` has the search for the pose
//! of the held brick.

use crate::hash::FastMap;
use crate::index::{FrameIndex, RayHit};
use brick_core::glam::{DVec3, IVec3};
use brick_core::math::{Aabb, Ray};
use brick_core::pack::BrickPack;
use brick_core::rot::Axis;
use brick_core::snap::{BrickHit, SnapContext, SnapEngine, SnapRequest, SnapResult, SnapSpace};
use brick_core::world::{Brick, BrickId, EventCursor, Frame, GameObject, ObjectId, WorldEvent};
use std::collections::BTreeMap;

/// What a ray hit, in the frame of the brick that it hit.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FrameHit {
    pub frame: Frame,
    pub id: BrickId,
    /// Distance from the ray origin. It is the same in the world and in the frame.
    pub t: f64,
    /// The hit point in the frame.
    pub point: DVec3,
    /// The direction out of the surface in the frame.
    pub normal: DVec3,
    /// The base and the direction of the stud, if the ray hit a stud.
    pub stud: Option<(IVec3, Axis)>,
}

/// The snap engine of the game. See the crate text for its rules.
#[derive(Default)]
pub(crate) struct Engine {
    cursor: EventCursor,
    frames: FastMap<Frame, FrameIndex>,
    /// The poses of the objects, in the order of their ids so that each answer is
    /// the same for the same world.
    objects: BTreeMap<ObjectId, GameObject>,
    scratch: Vec<u32>,
}

/// A point of the world in the frame of an object.
pub(crate) fn point_to_object(object: &GameObject, point: DVec3) -> DVec3 {
    object.quat.inverse() * (point - object.pos)
}

/// A ray of the world in the frame of an object.
fn ray_to_object(object: &GameObject, ray: &Ray) -> Ray {
    Ray { origin: point_to_object(object, ray.origin), dir: object.quat.inverse() * ray.dir }
}

impl Engine {
    /// Reads the new events of the world, or builds all data again.
    pub fn read_events(&mut self, ctx: &SnapContext) {
        let Some(events) = ctx.world.events_since(&mut self.cursor) else {
            self.frames.clear();
            self.objects = ctx.world.objects().map(|object| (object.id, *object)).collect();
            for brick in ctx.world.bricks() {
                self.add(ctx.pack, brick);
            }
            return;
        };
        for event in events {
            match event {
                WorldEvent::BrickAdded(brick) => self.add(ctx.pack, brick),
                WorldEvent::BrickRemoved { brick, .. } => self.remove(ctx.pack, brick),
                WorldEvent::ObjectSpawned { object, bricks } => {
                    self.objects.insert(object.id, *object);
                    for brick in bricks {
                        self.remove(ctx.pack, &Brick { frame: Frame::Studio, ..*brick });
                        self.add(ctx.pack, brick);
                    }
                }
                WorldEvent::ObjectMoved(object) => {
                    self.objects.insert(object.id, *object);
                }
                WorldEvent::ObjectRemoved(object) => {
                    self.objects.remove(&object.id);
                    self.frames.remove(&Frame::Object(object.id));
                }
                WorldEvent::BrickPainted { .. } | WorldEvent::StudioFrontChanged(_) => {}
            }
        }
    }

    fn add(&mut self, pack: &BrickPack, brick: &Brick) {
        self.frames.entry(brick.frame).or_default().insert(pack, brick);
    }

    fn remove(&mut self, pack: &BrickPack, brick: &Brick) {
        if let Some(index) = self.frames.get_mut(&brick.frame) {
            index.remove(pack, brick.id);
            if index.len() == 0 {
                self.frames.remove(&brick.frame);
            }
        }
    }

    /// The index of a frame. `None` for a frame without bricks.
    pub fn frame(&self, frame: Frame) -> Option<&FrameIndex> {
        self.frames.get(&frame)
    }

    /// The pose of an object.
    pub fn object(&self, id: ObjectId) -> Option<&GameObject> {
        self.objects.get(&id)
    }

    /// The objects with bricks, in the order of their ids.
    pub fn objects(&self) -> impl Iterator<Item = &GameObject> {
        self.objects.values()
    }

    /// The first brick that the ray hits. In the world this examines the bricks of
    /// the world and of all objects. In the studio it examines only the build.
    pub fn cast(
        &self,
        pack: &BrickPack,
        ray: &Ray,
        max: f64,
        space: SnapSpace,
    ) -> Option<FrameHit> {
        let hit_in = |frame: Frame, ray: &Ray, limit: f64| -> Option<FrameHit> {
            let RayHit { id, t, normal, stud } =
                self.frames.get(&frame)?.raycast(pack, ray, limit)?;
            Some(FrameHit { frame, id, t, point: ray.at(t), normal, stud })
        };
        if space == SnapSpace::Studio {
            return hit_in(Frame::Studio, ray, max);
        }
        let mut best = hit_in(Frame::World, ray, max);
        for object in self.objects.values() {
            let limit = best.map_or(max, |hit| hit.t);
            if let Some(hit) = hit_in(Frame::Object(object.id), &ray_to_object(object, ray), limit)
                && hit.t < limit
            {
                best = Some(hit);
            }
        }
        best
    }

    /// A direction of a frame in the space of the world.
    pub fn direction_to_world(&self, frame: Frame, direction: DVec3) -> DVec3 {
        match frame {
            Frame::Object(id) => self.objects.get(&id).map_or(direction, |o| o.quat * direction),
            Frame::World | Frame::Studio => direction,
        }
    }
}

impl SnapEngine for Engine {
    fn sync(&mut self, ctx: &SnapContext) {
        self.read_events(ctx);
    }

    fn solve(&mut self, ctx: &SnapContext, request: &SnapRequest) -> SnapResult {
        self.read_events(ctx);
        self.solve_request(ctx, request)
    }

    fn raycast(
        &mut self,
        ctx: &SnapContext,
        ray: &Ray,
        max_distance: f64,
        space: SnapSpace,
    ) -> Option<BrickHit> {
        self.read_events(ctx);
        let hit = self.cast(ctx.pack, ray, max_distance, space)?;
        Some(BrickHit {
            brick: *ctx.world.brick(hit.id)?,
            point: ray.at(hit.t),
            normal: self.direction_to_world(hit.frame, hit.normal),
            distance: hit.t,
        })
    }

    fn box_hits_brick(&mut self, ctx: &SnapContext, bounds: &Aabb) -> bool {
        self.read_events(ctx);
        let Self { frames, scratch, .. } = self;
        frames
            .get(&Frame::World)
            .is_some_and(|index| index.body_overlaps(ctx.pack, bounds, scratch))
    }
}
