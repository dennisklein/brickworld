//! Automatic and manual snap: which pose wins, and that the ghost stays calm.

mod common;

use brick_core::colors::ColorId;
use brick_core::glam::{DVec3, IVec3};
use brick_core::math::Ray;
use brick_core::pack::PartIndex;
use brick_core::rot::Rot;
use brick_core::snap::SnapStatus::{Blocked, NoConnection, Ok, OutOfReach};
use brick_core::snap::{SnapMode, SnapPose, SnapRequest, SnapSpace};
use brick_core::terrain::BlockValue;
use brick_core::units::{BRICK, PLATE};
use brick_core::world::Frame;
use common::*;

#[test]
fn snp_09_automatic_snap_prefers_many_studs() {
    let mut bench = Bench::new();
    let high = GROUND + 10 * BRICK;
    let plate = bench.put_world("plate-1x2", v(0, high, 0));
    // The middle of a 1 x 2 brick that is on the two studs of the plate.
    let on_both = (plate.pos + v(0, BRICK / 2, 0)).as_dvec3();
    let solve = |bench: &mut Bench, shift: f64| {
        let aim = on_both + DVec3::X * shift;
        bench.manual("brick-1x2", Rot::IDENTITY, at_distance(aim, 8.0), 8.0)
    };
    // 12 LDU to the side, the pose on one stud is nearer (8 LDU against 12 LDU). The
    // pose on two studs is almost as near, and it wins.
    assert_eq!(brief(&solve(&mut bench, 12.0)), (Ok, plate.pos + v(0, BRICK, 0), 2));
    // Farther to the side, the player wants the pose on one stud.
    assert_eq!(brief(&solve(&mut bench, 15.0)), (Ok, plate.pos + v(20, BRICK, 0), 1));
}

#[test]
fn snp_09_the_ghost_does_not_jump_between_options() {
    let mut bench = Bench::new();
    let y = GROUND as f64;
    let pose_at = |x: i32| SnapPose {
        frame: Frame::World,
        pos: v(x, GROUND + BRICK, 10),
        rot: Rot::IDENTITY,
    };
    let mut solve = |x: f64, previous: Option<SnapPose>| {
        let request = SnapRequest {
            previous,
            ..bench.request("brick-1x1", Rot::IDENTITY, down_to([x, y, 10.0]))
        };
        let result = bench.solve(&request);
        assert_eq!(result.status, Ok);
        result.pose
    };
    // Almost in the middle between the studs at x = 10 and x = 30. Without a pose
    // of the frame before, the nearer stud wins.
    assert_eq!(solve(19.5, None), pose_at(10));
    assert_eq!(solve(20.5, None), pose_at(30));
    // With it, the ghost stays where it is when the hand shakes.
    for start in [10, 30] {
        let mut pose = pose_at(start);
        for frame in 0..40 {
            pose = solve(if frame % 2 == 0 { 19.5 } else { 20.5 }, Some(pose));
            assert_eq!(pose, pose_at(start));
        }
    }
    // A slow move across 5 studs and back: each pose shows one time on each way.
    let steps: Vec<f64> = (2..=200).map(|i| i as f64 * 0.5).collect();
    let mut pose = solve(1.0, None);
    let mut seen = vec![pose.pos.x];
    for x in steps.iter().chain(steps.iter().rev()) {
        pose = solve(*x, Some(pose));
        if seen.last() != Some(&pose.pos.x) {
            seen.push(pose.pos.x);
        }
    }
    assert_eq!(seen, [10, 30, 50, 70, 90, 70, 50, 30, 10]);
}

#[test]
fn snp_10_manual_snap_selects_the_connection_nearest_to_the_distance() {
    let mut bench = Bench::new();
    // A level ray, half a brick above the ground. It hits nothing.
    let level = Ray { origin: DVec3::new(10.0, (GROUND + 12) as f64, 300.0), dir: DVec3::NEG_Z };
    assert_eq!(bench.auto("brick-1x1", level).status, NoConnection);
    let near = bench.manual("brick-1x1", Rot::IDENTITY, level, 5.25);
    assert_eq!(brief(&near), (Ok, v(10, GROUND + BRICK, 190), 1));
    let far = bench.manual("brick-1x1", Rot::IDENTITY, level, 8.25);
    assert_eq!(brief(&far), (Ok, v(10, GROUND + BRICK, 130), 1));
    // The distance has limits: 0.5 to 64 studs.
    let limit = bench.manual("brick-1x1", Rot::IDENTITY, level, 64.0);
    assert_eq!(bench.manual("brick-1x1", Rot::IDENTITY, level, 500.0), limit);
    let limit = bench.manual("brick-1x1", Rot::IDENTITY, level, 0.5);
    assert_eq!(bench.manual("brick-1x1", Rot::IDENTITY, level, 0.0), limit);
}

#[test]
fn snp_10_manual_snap_works_when_the_ray_points_at_the_sky() {
    let mut bench = Bench::new();
    for level in 1..=5 {
        bench.put_world("brick-1x1", v(10, GROUND + level * BRICK, 10));
    }
    // From the ground up, over the top of the tower.
    let top = v(10, GROUND + 6 * BRICK, 10);
    let eye = DVec3::new(10.0, (GROUND + 32) as f64, 210.0);
    let middle = top.as_dvec3() - DVec3::Y * 12.0;
    let up = ray(eye, middle);
    assert_eq!(bench.auto("brick-1x1", up).status, NoConnection);
    let studs = eye.distance(middle) / 20.0;
    let result = bench.manual("brick-1x1", Rot::IDENTITY, up, studs);
    assert_eq!(brief(&result), (Ok, top, 1));
}

#[test]
fn prt_04_a_brick_in_empty_space_has_no_connection() {
    let mut bench = Bench::new();
    let air = DVec3::new(123.0, (GROUND + 40 * BRICK) as f64, -45.0);
    let result = bench.manual("brick-2x4", Rot::IDENTITY, at_distance(air, 10.0), 10.0);
    assert_eq!((result.status, result.contacts), (NoConnection, 0));
    // The ghost shows at the aim point: the middle of its body is there.
    let middle = result.pose.pos.as_dvec3() - DVec3::Y * 12.0;
    assert!(middle.distance(air) < 1.0);
    assert_eq!(result.pose.frame, Frame::World);
}

#[test]
fn g_13_a_surface_that_is_too_far_away_is_out_of_reach() {
    let mut bench = Bench::new();
    let y = GROUND as f64;
    let down = |height: f64| Ray { origin: DVec3::new(10.0, y + height, 10.0), dir: DVec3::NEG_Y };
    // 140 studs are 2,800 LDU.
    assert_eq!(bench.auto("brick-1x1", down(2790.0)).status, Ok);
    let far = bench.auto("brick-1x1", down(2810.0));
    assert_eq!(brief(&far), (OutOfReach, v(10, GROUND + BRICK, 10), 0));
    // The same for a brick.
    bench.put_world("brick-2x2", v(0, GROUND + 50 * BRICK, 0));
    let cap = 1204.0;
    let near = bench.auto("brick-1x1", down(cap + 2790.0));
    assert_eq!((near.status, near.pose.pos.y), (Ok, GROUND + 51 * BRICK));
    assert_eq!(bench.auto("brick-1x1", down(cap + 2810.0)).status, OutOfReach);
    // Up into the sky: there is no surface.
    let up = Ray { origin: DVec3::new(10.0, y + 3000.0, 10.0), dir: DVec3::Y };
    assert_eq!(bench.auto("brick-1x1", up).status, NoConnection);
}

#[test]
fn g_17_bricks_stop_at_the_top_and_the_bottom_of_the_world() {
    let mut bench = Bench::new();
    let top = 384 * PLATE;
    // A brick whose studs are 1 plate below the top of the world.
    let high = bench.put_world("brick-1x1", v(10, top - PLATE, 10));
    let brick = bench.auto("brick-1x1", down_to(high.pos.as_dvec3()));
    assert_eq!(brief(&brick), (Blocked, high.pos + v(0, BRICK, 0), 1));
    let plate = bench.auto("plate-1x2", down_to(high.pos.as_dvec3()));
    assert_eq!((plate.status, plate.pose.pos.y), (Ok, top));
    // A brick does not hang below the bottom of the world.
    let below = DVec3::new(10.0, -12.0, 10.0);
    let result = bench.manual("brick-1x1", Rot::IDENTITY, at_distance(below, 6.0), 6.0);
    assert_eq!(brief(&result), (Blocked, v(10, 0, 10), 1));
}

#[test]
fn snp_09_the_ghost_stays_on_the_side_that_the_player_points_at() {
    let mut bench = Bench::new();
    // A roof of one plate. Two walls on it leave a gap of one stud.
    let high = GROUND + 10 * BRICK;
    let roof = bench.put_world("plate-2x4", v(0, high, 0));
    for level in 1..=3 {
        bench.put_world("brick-2x2", roof.pos + v(20, level * BRICK, 0));
        bench.put("brick-1x2", roof.pos + v(-30, level * BRICK, 0), rot(1), Frame::World);
    }
    // A 2 x 2 brick does not fit into the gap. It could hang below the roof, which
    // is near. The player points at the top, so it does not.
    let free = roof.pos.as_dvec3() + DVec3::new(-10.0, 0.0, 3.0);
    let result = bench.auto("brick-2x2", ray(free + DVec3::new(2.0, 200.0, 3.0), free));
    assert_eq!(result.status, Blocked);
    assert!(result.pose.pos.y > roof.pos.y);
    // From below, it hangs.
    let under = roof.pos.as_dvec3() + DVec3::new(-10.0, -8.0, 3.0);
    let result = bench.auto("brick-2x2", ray(under + DVec3::new(2.0, -200.0, 3.0), under));
    assert_eq!((result.status, result.pose.pos.y), (Ok, roof.pos.y - PLATE));
}

#[test]
fn snp_09_a_brick_does_not_go_on_a_top_that_the_player_cannot_see() {
    let mut bench = Bench::new();
    // A slab of terrain in the air, 1 plate thick.
    let gray = BlockValue::new(ColorId::GRAY, false);
    bench.set_cells((0..4).flat_map(|x| (0..4).map(move |z| v(x, 120, z))), gray);
    let (bottom, top) = (120 * PLATE, 121 * PLATE);
    // The edge of the slab, seen from below and from above.
    let edge = DVec3::new(80.0, (bottom + 4) as f64, 30.0);
    let from_below = bench.auto("brick-1x1", ray(edge + DVec3::new(150.0, -60.0, 0.0), edge));
    assert!(from_below.pose.pos.y <= bottom + BRICK, "{from_below:?}");
    let from_above = bench.auto("brick-1x1", ray(edge + DVec3::new(150.0, 60.0, 0.0), edge));
    assert_eq!(brief(&from_above), (Ok, v(70, top + BRICK, 30), 1));
}

#[test]
fn snp_09_the_ghost_goes_up_a_stair_of_terrain_one_stud_at_a_time() {
    let mut bench = Bench::new();
    // A hill: each step is 1 stud deep and 1 plate high, and it goes up along -X.
    let gray = BlockValue::new(ColorId::GRAY, false);
    for step in 1..=12 {
        bench.set_cells(
            (0..step).flat_map(|h| (-3..=3).map(move |z| v(-step, 95 + h + 1, z))),
            gray,
        );
    }
    // The eye is level with the hill and looks at it, so the ray hits the sides of
    // the steps as often as their tops.
    let eye = DVec3::new(400.0, (GROUND + 60) as f64, 10.0);
    let mut previous = None;
    let mut seen: Vec<IVec3> = Vec::new();
    for i in 0..=400 {
        let target =
            DVec3::new(-5.0 - f64::from(i) * 0.5, (GROUND + 4) as f64 + f64::from(i) * 0.2, 10.0);
        let request =
            SnapRequest { previous, ..bench.request("brick-1x1", Rot::IDENTITY, ray(eye, target)) };
        let result = bench.solve(&request);
        assert_eq!(result.status, Ok, "step {i}");
        previous = Some(result.pose);
        if seen.last() != Some(&result.pose.pos) {
            seen.push(result.pose.pos);
        }
    }
    // Each pose is one step higher than the pose before: no jump back or forward.
    assert!(seen.len() >= 8, "{seen:?}");
    for pair in seen.windows(2) {
        assert_eq!(pair[1] - pair[0], v(-20, PLATE, 0), "{seen:?}");
    }
}

#[test]
fn a_request_for_an_unknown_brick_gives_no_connection() {
    let mut bench = Bench::new();
    let request = SnapRequest {
        part: PartIndex(999),
        mode: SnapMode::Auto,
        ..bench.request("brick-1x1", Rot::IDENTITY, down_to([0.0, GROUND as f64, 0.0]))
    };
    assert_eq!(bench.solve(&request).status, NoConnection);
}

#[test]
fn a_ray_without_a_direction_gives_no_connection() {
    let mut bench = Bench::new();
    bench.put_world("brick-2x2", v(0, GROUND + BRICK, 0));
    for dir in [DVec3::ZERO, DVec3::NAN] {
        let still = Ray { origin: DVec3::new(0.0, (GROUND + 100) as f64, 0.0), dir };
        assert!(bench.raycast(&still, f64::INFINITY, SnapSpace::World).is_none());
        assert_eq!(bench.auto("brick-1x1", still).status, NoConnection);
        assert_eq!(bench.manual("brick-1x1", Rot::IDENTITY, still, 5.0).status, NoConnection);
    }
}
