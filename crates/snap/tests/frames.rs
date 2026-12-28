//! The three kinds of frames: the world, the studio build and objects. And how the
//! engine follows the changes of the world.

mod common;

use brick_core::glam::{DQuat, DVec3, EulerRot};
use brick_core::math::Ray;
use brick_core::rot::Rot;
use brick_core::snap::SnapStatus::{NoConnection, Ok};
use brick_core::snap::{SnapMode, SnapRequest, SnapSpace};
use brick_core::units::{BRICK, PLATE};
use brick_core::world::Frame;
use common::*;

fn studio(bench: &Bench, name: &str, ray: Ray) -> SnapRequest {
    SnapRequest { space: SnapSpace::Studio, ..bench.request(name, Rot::IDENTITY, ray) }
}

#[test]
fn obj_05_the_first_brick_of_a_build_is_free() {
    let mut bench = Bench::new();
    // On the floor of the studio (y = 0), on its stud grid.
    let result = bench.solve(&studio(&bench, "brick-2x4", down_to([33.0, 0.0, -47.0])));
    assert_eq!(brief(&result), (Ok, v(40, BRICK, -40), 0));
    assert_eq!(result.pose.frame, Frame::Studio);
    // A stud of the brick is in the center of a cell, as on terrain.
    let result = bench.solve(&studio(&bench, "brick-1x1", down_to([33.0, 0.0, -47.0])));
    assert_eq!(brief(&result), (Ok, v(30, BRICK, -50), 0));
    // With manual snap it is at the aim point.
    let air = DVec3::new(11.0, 203.0, 9.0);
    let manual = SnapRequest {
        mode: SnapMode::Manual { distance_studs: 6.0 },
        ..studio(&bench, "brick-1x1", at_distance(air, 6.0))
    };
    let result = bench.solve(&manual);
    assert_eq!(brief(&result), (Ok, v(10, 216, 10), 0));
    // An aim point below the floor: the brick stands on the floor.
    let manual = SnapRequest {
        mode: SnapMode::Manual { distance_studs: 6.0 },
        ..studio(&bench, "brick-1x1", at_distance([11.0, -70.0, 9.0], 6.0))
    };
    assert_eq!(brief(&bench.solve(&manual)), (Ok, v(10, BRICK, 10), 0));
    // A ray that does not hit the floor: the brick is in front of the camera.
    let up = Ray { origin: DVec3::new(0.0, 50.0, 0.0), dir: DVec3::Y };
    let result = bench.solve(&studio(&bench, "brick-1x1", up));
    // 12 studs up from y = 50. Its underside is at a full plate height.
    assert_eq!((result.status, result.pose.pos.y), (Ok, 35 * PLATE + BRICK));
}

#[test]
fn obj_06_the_next_bricks_must_connect_to_the_build() {
    let mut bench = Bench::new();
    let first = bench.solve(&studio(&bench, "brick-2x4", down_to([0.0, 0.0, 0.0])));
    let first = bench.place("brick-2x4", &first);
    assert_eq!(first.frame, Frame::Studio);
    // The floor is not a connection for the second brick.
    let away = bench.solve(&studio(&bench, "brick-2x4", down_to([400.0, 0.0, 0.0])));
    assert_eq!((away.status, away.contacts), (NoConnection, 0));
    assert_eq!(away.pose.frame, Frame::Studio);
    // The build is.
    let onto = first.pos.as_dvec3() + DVec3::new(3.0, 0.0, 2.0);
    let second = bench.solve(&studio(&bench, "brick-2x4", down_to(onto)));
    assert_eq!(brief(&second), (Ok, first.pos + v(0, BRICK, 0), 11));
    assert_eq!(second.pose.frame, Frame::Studio);
    // The studio has no terrain. In the world these positions are below the ground.
    assert!(first.pos.y < GROUND);
    // The floor is not a limit for the next bricks: the player can build down.
    let under = first.pos.as_dvec3() + DVec3::new(-30.0, -36.0, -10.0);
    let manual = SnapRequest {
        mode: SnapMode::Manual { distance_studs: 7.0 },
        ..studio(&bench, "brick-1x1", at_distance(under, 7.0))
    };
    assert_eq!(brief(&bench.solve(&manual)), (Ok, first.pos + v(-30, -BRICK, -10), 1));
    // The world does not see the build, and the studio does not see the world.
    let ray = down_to(onto);
    assert!(bench.raycast(&ray, 5000.0, SnapSpace::World).is_none());
    assert_eq!(bench.raycast(&ray, 5000.0, SnapSpace::Studio).unwrap().brick.id, first.id);
    assert_eq!(bench.auto("brick-2x4", ray).pose.frame, Frame::World);
}

#[test]
fn g_10_an_empty_studio_starts_again_with_a_free_brick() {
    let mut bench = Bench::new();
    let first = bench.solve(&studio(&bench, "brick-1x1", down_to([10.0, 0.0, 10.0])));
    let first = bench.place("brick-1x1", &first);
    let request = studio(&bench, "brick-1x1", down_to([210.0, 0.0, 10.0]));
    assert_eq!(bench.solve(&request).status, NoConnection);
    bench.world.remove_brick(first.id).unwrap();
    assert_eq!(brief(&bench.solve(&request)), (Ok, v(210, BRICK, 10), 0));
    // G-09: the same after the Discard button.
    bench.put("brick-1x1", v(10, BRICK, 10), Rot::IDENTITY, Frame::Studio);
    assert_eq!(bench.solve(&request).status, NoConnection);
    bench.world.discard_studio();
    assert_eq!(bench.solve(&request).status, Ok);
}

/// A build of one 2 x 4 brick, spawned high above the ground at an angle.
fn spawn_tilted(bench: &mut Bench) -> (Frame, DVec3, DQuat) {
    bench.put("brick-2x4", v(0, BRICK, 0), Rot::IDENTITY, Frame::Studio);
    let pos = DVec3::new(500.3, (GROUND + 400) as f64 + 0.7, -220.4);
    let quat = DQuat::from_euler(EulerRot::YXZ, 0.6, 0.35, -0.2);
    let object = bench.world.spawn_studio(pos, quat).unwrap();
    (Frame::Object(object.id), pos, quat)
}

#[test]
fn c_03_a_brick_snaps_to_an_object_at_any_angle() {
    let mut bench = Bench::new();
    let (frame, pos, quat) = spawn_tilted(&mut bench);
    let to_world = |local: DVec3| pos + quat * local;
    // Down on the cap of a stud of the object, in the space of the object.
    let cap = DVec3::new(-30.0, 28.0, -10.0);
    let aim = ray(to_world(cap + DVec3::new(40.0, 220.0, 60.0)), to_world(cap));
    let result = bench.auto("brick-1x1", aim);
    // The pose is in the frame of the object, so the ghost has the angle of the
    // object and the brick is exactly on the stud.
    assert_eq!(result.pose.frame, frame);
    assert_eq!(brief(&result), (Ok, v(-30, 2 * BRICK, -10), 1));
    let brick = bench.place("brick-1x1", &result);
    assert_eq!((brick.frame, bench.world.frame_len(frame)), (frame, 2));

    // The 90 degree steps are relative to the object.
    let cap = DVec3::new(-30.0, 52.0, -7.0);
    let aim = |bench: &Bench, pos: DVec3, quat: DQuat| {
        let from = pos + quat * (cap + DVec3::new(40.0, 220.0, 60.0));
        bench.request("brick-1x2", rot(1), ray(from, pos + quat * cap))
    };
    let turned = bench.solve(&aim(&bench, pos, quat));
    assert_eq!(turned.pose.frame, frame);
    assert_eq!(turned.pose.rot, rot(1));
    assert_eq!(brief(&turned), (Ok, v(-30, 3 * BRICK, 0), 1));

    // The object flies away. The answer in its frame stays the same.
    let Frame::Object(id) = frame else { unreachable!() };
    let (pos, quat) = (DVec3::new(-3000.0, 2000.0, 77.7), DQuat::from_rotation_z(2.0));
    bench.world.move_object(id, pos, quat).unwrap();
    assert_eq!(bench.solve(&aim(&bench, pos, quat)), turned);
    // The normal of a hit is in the space of the world.
    let hit = bench.raycast(&aim(&bench, pos, quat).ray, 5000.0, SnapSpace::World).unwrap();
    assert_eq!(hit.brick.id, brick.id);
    assert!(hit.normal.distance(quat * DVec3::Y) < 1e-9);
    assert!(hit.point.distance(pos + quat * cap) < 1e-6);
}

#[test]
fn c_03_manual_snap_finds_an_object() {
    let mut bench = Bench::new();
    let (frame, pos, quat) = spawn_tilted(&mut bench);
    // The middle of a 1 x 1 brick on a stud of the object.
    let middle = pos + quat * DVec3::new(30.0, 36.0, 10.0);
    let result = bench.manual("brick-1x1", Rot::IDENTITY, at_distance(middle, 20.0), 20.0);
    assert_eq!(result.pose.frame, frame);
    assert_eq!(brief(&result), (Ok, v(30, 2 * BRICK, 10), 1));
}

#[test]
fn c_03_a_brick_of_an_object_does_not_collide_with_the_world() {
    let mut bench = Bench::new();
    bench.put("brick-2x4", v(0, BRICK, 0), Rot::IDENTITY, Frame::Studio);
    let pos = DVec3::new(1000.5, (GROUND + 300) as f64 + 0.25, 40.75);
    let object = bench.world.spawn_studio(pos, DQuat::IDENTITY).unwrap();
    // A brick of the world is where the next brick of the object goes (REM-08: an
    // object goes through all things).
    bench.put_world("brick-2x2", v(970, GROUND + 348, 30));
    let middle = pos + DVec3::new(-30.0, 36.0, -10.0);
    let result = bench.manual("brick-1x1", Rot::IDENTITY, at_distance(middle, 9.0), 9.0);
    assert_eq!(result.pose.frame, Frame::Object(object.id));
    assert_eq!(brief(&result), (Ok, v(-30, 2 * BRICK, -10), 1));
    // G-02: for terrain, only the bricks of the world frame count.
    let inside_object = v(1000, GROUND + 304, 40);
    assert!(!bench.box_hits_brick(inside_object, inside_object + v(20, PLATE, 20)));
    let inside_brick = v(960, GROUND + 330, 20);
    assert!(bench.box_hits_brick(inside_brick, inside_brick + v(20, PLATE, 20)));
}

#[test]
fn g_02_a_box_hits_a_brick_only_when_it_goes_into_its_body() {
    let mut bench = Bench::new();
    let brick = bench.put_world("brick-2x4", v(0, GROUND + BRICK, 0));
    assert_eq!(brick.pos.y - BRICK, GROUND);
    // The cell of a terrain block: 20 x 8 x 20.
    let cell = |x: i32, y: i32, z: i32| {
        let min = v(x * 20, y * PLATE, z * 20);
        bench.box_hits_brick(min, min + v(20, PLATE, 20))
    };
    let mut cell = cell;
    assert!(cell(0, 96, 0) && cell(-2, 98, -1) && cell(1, 97, 0));
    // Next to it, above its body (where its studs are) and below it.
    assert!(!cell(2, 96, 0) && !cell(0, 96, 1) && !cell(0, 99, 0) && !cell(0, 95, 0));
}

#[test]
fn a_ray_gives_the_brick_the_point_the_normal_and_the_distance() {
    let mut bench = Bench::new();
    let near = bench.put_world("brick-2x2", v(0, GROUND + BRICK, 0));
    let far = bench.put_world("brick-2x2", v(0, GROUND + BRICK, -200));
    let level = (GROUND + 12) as f64;
    let ray = Ray { origin: DVec3::new(5.0, level, 300.0), dir: DVec3::NEG_Z };
    let hit = bench.raycast(&ray, 2800.0, SnapSpace::World).unwrap();
    assert_eq!(hit.brick, near);
    assert_eq!(
        (hit.point, hit.normal, hit.distance),
        (DVec3::new(5.0, level, 20.0), DVec3::Z, 280.0)
    );
    assert!(bench.raycast(&ray, 279.0, SnapSpace::World).is_none());
    // A ray that goes only through a stud hits the brick too.
    let over =
        Ray { origin: DVec3::new(10.0, (GROUND + BRICK + 2) as f64, 300.0), dir: DVec3::NEG_Z };
    let hit = bench.raycast(&over, 2800.0, SnapSpace::World).unwrap();
    assert_eq!((hit.brick.id, hit.distance), (near.id, 300.0 - 16.0));
    // PRT-07: after a deletion, the ray goes on to the next brick.
    bench.world.remove_brick(near.id).unwrap();
    let hit = bench.raycast(&ray, 2800.0, SnapSpace::World).unwrap();
    assert_eq!((hit.brick.id, hit.distance), (far.id, 480.0));
    // COL-05: the hit has the color of the brick as it is.
    bench.world.paint_brick(far.id, brick_core::colors::ColorId::GRAY).unwrap();
    let hit = bench.raycast(&ray, 2800.0, SnapSpace::World).unwrap();
    assert_eq!(hit.brick.color, brick_core::colors::ColorId::GRAY);
}

#[test]
fn prt_07_a_ray_in_the_plane_between_two_bricks_hits_the_wall() {
    // The planes x = 0 and x = 40. The first one is also a border of the index.
    for plane in [0, 40] {
        let mut bench = Bench::new();
        let left = bench.put_world("brick-2x2", v(plane - 20, GROUND + BRICK, 0));
        let right = bench.put_world("brick-2x2", v(plane + 20, GROUND + BRICK, 0));
        // The player looks along -Z and moves the mouse only up and down, so the
        // ray has no X component.
        let x = f64::from(plane);
        let level = f64::from(GROUND + 12);
        let ray = ray(DVec3::new(x, level + 60.0, 300.0), DVec3::new(x, level, 20.0));
        assert_eq!(ray.dir.x, 0.0);
        let hit = bench.raycast(&ray, 2800.0, SnapSpace::World).expect("no gap in the wall");
        assert!(hit.brick == left || hit.brick == right);
        assert_eq!(hit.normal, DVec3::Z);
        assert!((hit.point - DVec3::new(x, level, 20.0)).length() < 1e-6);
        // The ghost goes in front of the wall, not behind it.
        let result = bench.auto("brick-1x1", ray);
        assert_eq!((result.status, result.pose.pos.z), (Ok, 30));
    }
}

#[test]
fn c_02_a_brick_stays_when_its_support_goes_away() {
    let mut bench = Bench::new();
    let lower = bench.auto("brick-2x2", down_to([3.0, GROUND as f64, 4.0]));
    let lower = bench.place("brick-2x2", &lower);
    let upper = bench.auto("brick-2x2", down_to(lower.pos.as_dvec3() + DVec3::new(3.0, 0.0, 4.0)));
    let upper = bench.place("brick-2x2", &upper);
    bench.world.remove_brick(lower.id).unwrap();
    // The upper brick is in the air now, and it is a connection as before.
    let onto = upper.pos.as_dvec3() + DVec3::new(3.0, 0.0, 4.0);
    let hit = bench.raycast(&down_to(onto), 2800.0, SnapSpace::World).unwrap();
    assert_eq!(hit.brick.id, upper.id);
    let third = bench.auto("brick-2x2", down_to(onto));
    assert_eq!(brief(&third), (Ok, upper.pos + v(0, BRICK, 0), 5));
    // The place of the deleted brick is free again. A brick there connects to the
    // ground (4 studs and the tube) and to the brick above it (the same).
    let ground = DVec3::new(3.0, GROUND as f64, 4.0);
    let again = bench.auto("brick-2x2", ray(ground + DVec3::new(150.0, 20.0, 0.0), ground));
    assert_eq!(brief(&again), (Ok, lower.pos, 10));
}

#[test]
fn the_engine_follows_the_events_of_the_world() {
    let mut bench = Bench::new();
    let level = (GROUND + 12) as f64;
    let ray = Ray { origin: DVec3::new(5.0, level, 300.0), dir: DVec3::NEG_Z };
    assert!(bench.raycast(&ray, 2800.0, SnapSpace::World).is_none());
    let brick = bench.put_world("brick-2x2", v(0, GROUND + BRICK, 0));
    bench.world.end_frame();
    assert_eq!(bench.raycast(&ray, 2800.0, SnapSpace::World).unwrap().brick.id, brick.id);
    // The engine does not read for some frames: it builds its data again.
    let second = bench.put_world("brick-2x2", v(0, GROUND + BRICK, 100));
    for _ in 0..3 {
        bench.world.end_frame();
    }
    assert_eq!(bench.raycast(&ray, 2800.0, SnapSpace::World).unwrap().brick.id, second.id);
    // A loaded world replaces all data.
    let snapshot = bench.world.snapshot();
    bench.world.remove_brick(second.id).unwrap();
    assert_eq!(bench.raycast(&ray, 2800.0, SnapSpace::World).unwrap().brick.id, brick.id);
    bench.world.load(&snapshot).unwrap();
    assert_eq!(bench.raycast(&ray, 2800.0, SnapSpace::World).unwrap().brick.id, second.id);
    // OBJ-09: a spawn moves the bricks of the studio into the frame of the object.
    let part = bench.put("brick-2x2", v(0, BRICK, 0), Rot::IDENTITY, Frame::Studio);
    let down = Ray { origin: DVec3::new(0.0, 500.0, 0.0), dir: DVec3::NEG_Y };
    assert_eq!(bench.raycast(&down, 2800.0, SnapSpace::Studio).unwrap().brick.id, part.id);
    let object = bench.world.spawn_studio(DVec3::new(0.0, 3000.0, 0.0), DQuat::IDENTITY).unwrap();
    assert!(bench.raycast(&down, 2800.0, SnapSpace::Studio).is_none());
    let down = Ray { origin: DVec3::new(0.0, 3500.0, 0.0), dir: DVec3::NEG_Y };
    let hit = bench.raycast(&down, 2800.0, SnapSpace::World).unwrap();
    assert_eq!((hit.brick.id, hit.brick.frame), (part.id, Frame::Object(object.id)));
    // G-26: the object goes away with its bricks.
    bench.world.remove_object(object.id).unwrap();
    assert!(bench.raycast(&down, 1000.0, SnapSpace::World).is_none());
}
