//! The body of a group of bricks as one thing: its size, and where it has space in the
//! world. The studio uses it to spawn an object (G-05), and remote control uses it for
//! the chase camera (REM-03) and to park an object (G-27).

use crate::camera::FLIGHT_MAX_Y;
use crate::math::{Aabb, Ray};
use crate::pack::BrickPack;
use crate::rot::{Axis, Rot};
use crate::snap::{SnapContext, SnapEngine};
use crate::terrain::CELL_SIZE;
use crate::units::{FIELD_OF_VIEW_DEGREES, PLATE, STUD};
use crate::world::{Frame, GameObject, ObjectId, World};
use glam::{DMat3, DQuat, DVec3, IVec3};

/// The camera is not nearer to an object than this, also when the object is small.
const NEAREST_VIEW: f64 = (8 * STUD) as f64;
/// The free space around an object on the screen: 1.1 is 10 percent.
const VIEW_MARGIN: f64 = 1.1;
/// Boxes that overlap by less than this only touch. The pose of an object has rounding
/// errors.
const TOUCH: f64 = 0.01;

/// How far below the surface of a brick [`Body::solid_point`] is, so that a ray to it hits
/// the brick for sure.
const SKIN: f64 = 4.0;

/// The quarter turns about +Y, 0 to 3, that are nearest to a yaw in radians.
pub fn nearest_quarter(yaw: f64) -> u8 {
    (yaw / std::f64::consts::FRAC_PI_2).round().rem_euclid(4.0) as u8 % 4
}

/// A pose of an object that is level and on the stud grid of the world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LevelPose {
    /// A corner of the terrain cells, so the studs of the object agree with the ground.
    pub pos: IVec3,
    /// The quarter turns about +Y, 0 to 3.
    pub turns: u8,
}

impl LevelPose {
    fn rot(&self) -> Rot {
        Rot::about(Axis::PY, i32::from(self.turns))
    }

    /// The position for [`World::move_object`].
    pub fn position(&self) -> DVec3 {
        self.pos.as_dvec3()
    }

    /// The direction for [`World::move_object`].
    pub fn quat(&self) -> DQuat {
        self.rot().quat()
    }

    /// A point of the object frame in world space.
    pub fn to_world(&self, local: DVec3) -> DVec3 {
        self.position() + self.rot().apply_f64(local)
    }

    fn box_to_world(&self, local: &Aabb) -> Aabb {
        let (a, b) = (self.to_world(local.min), self.to_world(local.max));
        Aabb::new(a.min(b), a.max(b))
    }
}

/// The collision boxes of all bricks of a frame, in that frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    boxes: Vec<Aabb>,
    bounds: Aabb,
}

impl Body {
    /// The body of the bricks of a frame. `None` if the frame has no brick.
    pub fn of_frame(world: &World, pack: &BrickPack, frame: Frame) -> Option<Self> {
        let mut boxes = Vec::new();
        for brick in world.bricks_in(frame) {
            let Some(def) = pack.get(brick.part) else { continue };
            let place = |point| brick.pos.as_dvec3() + brick.rot.apply_f64(point);
            boxes.extend(def.collision.iter().map(|part| {
                let (a, b) = (place(part.min), place(part.max));
                Aabb::new(a.min(b), a.max(b))
            }));
        }
        let bounds = Aabb::of_points(boxes.iter().flat_map(|part| [part.min, part.max]))?;
        Some(Self { boxes, bounds })
    }

    /// G-04: the center, in the frame. The object turns around it.
    pub fn center(&self) -> DVec3 {
        (self.bounds.min + self.bounds.max) / 2.0
    }

    /// The point in the bricks that is nearest to the center, a little below a surface.
    /// The center itself can be in a hole.
    pub fn solid_point(&self) -> DVec3 {
        let center = self.center();
        let points = self.boxes.iter().map(|part| {
            let skin = DVec3::splat(SKIN).min((part.max - part.min) / 2.0);
            center.clamp(part.min + skin, part.max - skin)
        });
        points
            .min_by(|a, b| a.distance_squared(center).total_cmp(&b.distance_squared(center)))
            .unwrap_or(center)
    }

    /// REM-03, G-05: a camera that looks at `point` of the frame from this distance sees
    /// all of the body, from each side.
    pub fn view_distance(&self, point: DVec3) -> f64 {
        let radius = (point - self.bounds.min).abs().max((self.bounds.max - point).abs()).length();
        let half_view = f64::from(FIELD_OF_VIEW_DEGREES).to_radians() / 2.0;
        (radius / half_view.sin() * VIEW_MARGIN).max(NEAREST_VIEW)
    }

    /// The level pose on the stud grid that puts `point` of the frame nearest to `target`
    /// in the world.
    pub fn level_pose(&self, point: DVec3, target: DVec3, turns: u8) -> LevelPose {
        let turned = LevelPose { pos: IVec3::ZERO, turns: turns % 4 };
        let cell = CELL_SIZE.as_dvec3();
        let corner = ((target - turned.to_world(point)) / cell).round();
        LevelPose { pos: corner.as_ivec3() * CELL_SIZE, ..turned }
    }

    /// The distance at which a ray hits the body in this pose.
    pub fn raycast(&self, pose: &LevelPose, ray: &Ray) -> Option<f64> {
        let hits = self.boxes.iter().filter_map(|part| pose.box_to_world(part).ray_distance(ray));
        hits.min_by(f64::total_cmp)
    }

    /// G-05, G-27: moves the pose up, one plate at a time, until no block, no brick and
    /// no different object is in the way and `good` accepts the pose. If no such pose
    /// exists, the result is the lowest free pose. `own` is the object that moves.
    pub fn raise_until_free(
        &self,
        ctx: &SnapContext,
        snap: &mut dyn SnapEngine,
        start: LevelPose,
        own: Option<ObjectId>,
        mut good: impl FnMut(&mut dyn SnapEngine, &LevelPose) -> bool,
    ) -> LevelPose {
        let area = start.box_to_world(&self.bounds);
        let others: Vec<Aabb> = ctx
            .world
            .objects()
            .filter(|object| Some(object.id) != own)
            .flat_map(|object| object_boxes(ctx, object))
            .filter(|other| {
                let beside = area.max.cmple(other.min) | other.max.cmple(area.min);
                !beside.x && !beside.z
            })
            .collect();
        let blocked = |snap: &mut dyn SnapEngine, part: &Aabb| {
            ctx.terrain.box_hits_terrain(part)
                || snap.box_hits_brick(ctx, part)
                || others.iter().any(|other| other.overlaps(part))
        };
        let top = FLIGHT_MAX_Y - f64::from(PLATE);
        let (mut pose, mut lowest_free) = (start, None);
        // The box that was in the way one plate below is probably in the way again.
        let mut first = 0;
        loop {
            let accepted = good(snap, &pose);
            if accepted || lowest_free.is_none() {
                let count = self.boxes.len();
                let hit = (0..count)
                    .map(|i| (first + i) % count)
                    .find(|i| blocked(snap, &pose.box_to_world(&self.boxes[*i])));
                match hit {
                    Some(index) => first = index,
                    None if accepted => return pose,
                    None => lowest_free = Some(pose),
                }
            }
            if pose.to_world(self.center()).y > top {
                return lowest_free.unwrap_or(pose);
            }
            pose.pos.y += PLATE;
        }
    }
}

/// The boxes of an object in the world. A box that is not level becomes the level box
/// around it.
fn object_boxes(ctx: &SnapContext, object: &GameObject) -> Vec<Aabb> {
    let body = Body::of_frame(ctx.world, ctx.pack, Frame::Object(object.id));
    let around = |part: &Aabb| {
        let half = (part.max - part.min) / 2.0;
        let turn = DMat3::from_quat(object.quat);
        let reach =
            turn.x_axis.abs() * half.x + turn.y_axis.abs() * half.y + turn.z_axis.abs() * half.z;
        let middle = object.to_world(part.min + half);
        let reach = reach - TOUCH;
        Aabb::new(middle - reach, middle + reach)
    };
    body.iter().flat_map(|body| &body.boxes).map(around).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::colors::ColorId;
    use crate::null::{NullSnap, NullTerrain};
    use crate::pack::{BrickDef, BrickFamily, BrickSize, PartIndex};
    use crate::world::BrickInit;
    use std::f64::consts::FRAC_PI_2;

    /// A pack with one brick: 2 x 4 studs, longer along X, with its origin at the top.
    fn pack() -> BrickPack {
        let body = Aabb::new(DVec3::new(-40.0, -24.0, -20.0), DVec3::new(40.0, 0.0, 20.0));
        BrickPack::new(vec![BrickDef {
            id: "test".into(),
            name: "Test".into(),
            family: BrickFamily::Brick,
            size: BrickSize { width: 4.0, depth: 2.0, height: 3.0 },
            bounds: body,
            collision: vec![body],
            connectors: Vec::new(),
            lods: Default::default(),
            thumbnail: None,
        }])
    }

    fn build(world: &mut World, positions: &[IVec3], rot: Rot) {
        for &pos in positions {
            let (part, color) = (PartIndex(0), ColorId::RED);
            let init = BrickInit { part, color, pos, rot, frame: Frame::Studio };
            world.add_brick(init).unwrap();
        }
    }

    fn body(positions: &[IVec3], rot: Rot) -> Body {
        let mut world = World::new();
        build(&mut world, positions, rot);
        Body::of_frame(&world, &pack(), Frame::Studio).unwrap()
    }

    #[test]
    fn g_04_the_body_has_its_center_in_the_middle_of_all_bricks() {
        assert_eq!(Body::of_frame(&World::new(), &pack(), Frame::Studio), None);
        let turned = body(&[IVec3::new(0, 24, 0)], Rot::about(Axis::PY, 1));
        assert_eq!(turned.bounds.max, DVec3::new(20.0, 24.0, 40.0));
        // The middle of two bricks is empty, but the solid point is in one of them.
        let two = body(&[IVec3::new(-100, 24, 0), IVec3::new(100, 24, 0)], Rot::IDENTITY);
        assert_eq!(two.center(), DVec3::new(0.0, 12.0, 0.0));
        assert_eq!(two.solid_point().x.abs(), 64.0);
    }

    #[test]
    fn rem_03_the_view_distance_grows_with_the_body() {
        let small = body(&[IVec3::ZERO], Rot::IDENTITY);
        assert_eq!(small.view_distance(small.center()), NEAREST_VIEW);
        let large = body(&[IVec3::X * -1000, IVec3::X * 1000], Rot::IDENTITY);
        let angle = (1040.0 / large.view_distance(large.center())).asin().to_degrees();
        assert!(angle > 25.0 && angle < 35.0, "{angle}");
        let end = large.bounds.max;
        assert!(large.view_distance(end) > 1.9 * large.view_distance(large.center()));
    }

    #[test]
    fn g_27_a_level_pose_is_on_the_stud_grid_and_near_the_wanted_center() {
        let body = body(&[IVec3::new(20, 24, 10), IVec3::new(60, 48, 50)], Rot::IDENTITY);
        let wanted = DVec3::new(1234.5, 777.7, -3210.9);
        for turns in 0..4 {
            let pose = body.level_pose(body.center(), wanted, turns);
            assert_eq!(pose.pos % CELL_SIZE, IVec3::ZERO);
            let off = (pose.to_world(body.center()) - wanted).abs();
            assert!(off.cmple(DVec3::new(10.0, 4.0, 10.0)).all(), "{off}");
            let object_way = pose.position() + pose.quat() * body.center();
            assert!(object_way.distance(pose.to_world(body.center())) < 1e-9);
        }
    }

    #[test]
    fn g_27_the_nearest_quarter_turn_of_each_yaw() {
        let yaws = [0.0, 0.7, 0.8, FRAC_PI_2, 3.1, -3.1, -FRAC_PI_2, -0.7];
        assert_eq!(yaws.map(nearest_quarter), [0, 0, 1, 1, 2, 2, 3, 0]);
    }

    #[test]
    fn g_05_a_body_goes_above_a_different_object_and_not_above_itself() {
        let (pack, terrain, mut world) = (pack(), NullTerrain::default(), World::new());
        build(&mut world, &[IVec3::new(0, 24, 0)], Rot::IDENTITY);
        let body = Body::of_frame(&world, &pack, Frame::Studio).unwrap();
        let start = LevelPose { pos: IVec3::new(0, 800, 0), turns: 0 };
        let other = world.spawn_studio(start.position(), start.quat()).unwrap();
        let ctx = SnapContext { world: &world, pack: &pack, terrain: &terrain };
        let raise = |own, good: fn(&LevelPose) -> bool| {
            body.raise_until_free(&ctx, &mut NullSnap, start, own, |_, pose| good(pose)).pos.y
        };
        assert_eq!(raise(None, |_| true), 824, "it touches the object below it");
        assert_eq!(raise(Some(other.id), |_| true), 800);
        assert_eq!(raise(None, |pose| pose.pos.y > 900), 904);
        assert_eq!(raise(None, |_| false), 824, "no good pose: the lowest free one");
    }

    #[test]
    fn g_05_a_ray_hits_the_body_in_its_pose() {
        let body = body(&[IVec3::ZERO], Rot::IDENTITY);
        let ray = Ray { origin: DVec3::new(0.0, -12.0, 500.0), dir: DVec3::NEG_Z };
        let hit = |turns| body.raycast(&LevelPose { pos: IVec3::ZERO, turns }, &ray);
        assert_eq!((hit(0), hit(1)), (Some(480.0), Some(460.0)));
        let away = LevelPose { pos: IVec3::X * 100, turns: 0 };
        assert_eq!(body.raycast(&away, &ray), None);
    }
}
