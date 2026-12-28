//! A simple snap engine for the tests of modules that need to hit bricks.

use brick_core::glam::DVec3;
use brick_core::math::{Aabb, Ray};
use brick_core::null::NullSnap;
use brick_core::snap::{BrickHit, SnapContext, SnapEngine, SnapRequest, SnapResult, SnapSpace};
use brick_core::world::{Brick, Frame};

/// It examines the collision boxes of all bricks in each call, so it is slow and always
/// current. It does not know studs and connections: `solve` finds nothing.
pub struct BoxSnap;

/// The collision boxes of a brick in its frame.
fn boxes(ctx: &SnapContext, brick: &Brick) -> Vec<Aabb> {
    let place = |point: DVec3| brick.pos.as_dvec3() + brick.rot.apply_f64(point);
    let turned = |part: &Aabb| Aabb::of_points([place(part.min), place(part.max)]);
    ctx.pack.brick(brick.part).collision.iter().filter_map(turned).collect()
}

impl SnapEngine for BoxSnap {
    fn sync(&mut self, _ctx: &SnapContext) {}

    fn solve(&mut self, ctx: &SnapContext, request: &SnapRequest) -> SnapResult {
        NullSnap.solve(ctx, request)
    }

    fn raycast(
        &mut self,
        ctx: &SnapContext,
        ray: &Ray,
        max_distance: f64,
        space: SnapSpace,
    ) -> Option<BrickHit> {
        let hit = |brick: &Brick| {
            let local = match brick.frame {
                Frame::Object(id) => {
                    let object = ctx.world.object(id)?;
                    let back = object.quat.inverse();
                    Ray { origin: back * (ray.origin - object.pos), dir: back * ray.dir }
                }
                Frame::World | Frame::Studio => *ray,
            };
            let hits = boxes(ctx, brick).into_iter().filter_map(|part| part.ray_distance(&local));
            let distance = hits.min_by(f64::total_cmp).filter(|hit| *hit <= max_distance)?;
            let (point, normal) = (ray.at(distance), -ray.dir);
            Some(BrickHit { brick: *brick, point, normal, distance })
        };
        ctx.world
            .bricks()
            .filter(|brick| (brick.frame == Frame::Studio) == (space == SnapSpace::Studio))
            .filter_map(hit)
            .min_by(|a, b| a.distance.total_cmp(&b.distance))
    }

    fn box_hits_brick(&mut self, ctx: &SnapContext, bounds: &Aabb) -> bool {
        ctx.world
            .bricks_in(Frame::World)
            .any(|brick| boxes(ctx, brick).iter().any(|part| part.overlaps(bounds)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FlatTerrain, fixture_pack};
    use brick_core::colors::ColorId;
    use brick_core::glam::{DQuat, IVec3};
    use brick_core::rot::Rot;
    use brick_core::world::{BrickInit, World};

    #[test]
    fn hits_the_bricks_of_the_world_and_of_turned_objects() {
        let (pack, terrain, mut world) = (fixture_pack(), FlatTerrain::new(1), World::new());
        let part = pack.find("fixture:brick-2x4").unwrap();
        let add = |world: &mut World, frame, pos| {
            let (color, rot) = (ColorId::RED, Rot::IDENTITY);
            world.add_brick(BrickInit { part, color, pos, rot, frame }).unwrap()
        };
        add(&mut world, Frame::Studio, IVec3::ZERO);
        // The object is nearer to the start of the ray than the brick of the world.
        let quarter = DQuat::from_rotation_y(std::f64::consts::FRAC_PI_2);
        let object = world.spawn_studio(DVec3::Z * 100.0, quarter).unwrap();
        let brick = add(&mut world, Frame::World, IVec3::ZERO);

        let ctx = SnapContext { world: &world, pack: &pack, terrain: &terrain };
        let ray = Ray { origin: DVec3::new(0.0, -12.0, 500.0), dir: DVec3::NEG_Z };
        let hit = BoxSnap.raycast(&ctx, &ray, 1e3, SnapSpace::World).unwrap();
        assert_eq!(hit.brick.frame, Frame::Object(object.id));
        assert!((hit.distance - 360.0).abs() < 1e-9, "{}", hit.distance);
        assert_eq!(BoxSnap.raycast(&ctx, &ray, 300.0, SnapSpace::World), None);
        assert_eq!(BoxSnap.raycast(&ctx, &ray, 1e3, SnapSpace::Studio), None);

        let around = |pos: IVec3| Aabb::from_ints(pos - IVec3::ONE, pos + IVec3::ONE);
        assert!(BoxSnap.box_hits_brick(&ctx, &around(brick.pos)));
        assert!(!BoxSnap.box_hits_brick(&ctx, &around(IVec3::Z * 100)), "an object");
    }
}
