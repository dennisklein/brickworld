//! Which connectors fit together: studs, sockets, tubes, side studs, hanging bricks.

mod common;

use brick_core::colors::ColorId;
use brick_core::glam::{DQuat, DVec3, IVec3};
use brick_core::rot::Rot;
use brick_core::snap::SnapStatus::{Blocked, NoConnection, Ok};
use brick_core::snap::{SnapPose, SnapRequest};
use brick_core::terrain::BlockValue;
use brick_core::units::{BRICK, PLATE};
use brick_core::world::Frame;
use common::*;

#[test]
fn snp_02_sockets_snap_to_the_open_studs_of_terrain() {
    let mut bench = Bench::new();
    let result = bench.auto("brick-2x4", down_to([5.0, GROUND as f64, 5.0]));
    // 8 sockets on 8 studs, and each of the 3 tubes between 4 studs.
    assert_eq!(brief(&result), (Ok, v(0, GROUND + BRICK, 0), 11));
    assert_eq!(result.pose.frame, Frame::World);
    let result = bench.auto("plate-1x2", down_to([52.0, GROUND as f64, -28.0]));
    assert_eq!(brief(&result), (Ok, v(60, GROUND + PLATE, -30), 2));
}

#[test]
fn snp_02_no_snap_to_smooth_tiles() {
    let mut bench = Bench::new();
    // An area of 11 x 11 tiles around the origin.
    let cells = (-5..=5).flat_map(|x| (-5..=5).map(move |z| v(x, 95, z)));
    bench.set_cells(cells, BlockValue::new(ColorId::GRAY, true));
    let result = bench.auto("brick-1x1", down_to([10.0, GROUND as f64, 10.0]));
    assert_eq!((result.status, result.contacts), (NoConnection, 0));
    // The same for a brick with a smooth top.
    let mut bench = Bench::new();
    let tile = bench.put_world("tile-1x2", v(0, GROUND + PLATE, 10));
    let top = (GROUND + PLATE) as f64;
    let result = bench.auto("brick-1x1", down_to([0.0, top, 10.0]));
    // The nearest connection is a stud of the ground next to the tile.
    assert_eq!(result.status, Ok);
    assert_eq!(result.pose.pos.y, GROUND + BRICK);
    let away = (result.pose.pos - tile.pos).abs();
    assert!(away.x >= 30 || away.z >= 20, "the brick is not on the tile");
}

#[test]
fn snp_02_no_snap_to_covered_studs() {
    let mut bench = Bench::new();
    let first = bench.put_world("brick-1x1", v(10, GROUND + BRICK, 10));
    // Manual snap aims at the middle of the brick that covers the stud.
    let middle = first.pos.as_dvec3() - DVec3::Y * 12.0;
    let result = bench.manual("brick-1x1", Rot::IDENTITY, at_distance(middle, 8.0), 8.0);
    assert_eq!(result.status, Ok);
    assert_ne!(result.pose.pos, first.pos);
    // A shaft of 1 x 1 cells with a brick at its bottom has no other free stud.
    let mut bench = Bench::new();
    bench.set_cells((80..96).map(|y| v(0, y, 0)), BlockValue::EMPTY);
    let first = bench.put_world("brick-1x1", v(10, 80 * PLATE + BRICK, 10));
    let middle = first.pos.as_dvec3() - DVec3::Y * 12.0;
    let result = bench.manual("plate-1x2", Rot::IDENTITY, at_distance(middle, 8.0), 8.0);
    assert_ne!(result.status, Ok);
}

#[test]
fn snp_01_bricks_are_flush_and_the_engine_never_turns_the_brick() {
    let mut bench = Bench::new();
    let first = bench.auto("brick-2x4", down_to([5.0, GROUND as f64, 5.0]));
    let first = bench.place("brick-2x4", &first);
    let top = first.pos.as_dvec3();
    let second = bench.auto("brick-2x4", down_to(top + DVec3::new(3.0, 0.0, 2.0)));
    assert_eq!(brief(&second), (Ok, first.pos + v(0, BRICK, 0), 11));
    // A 1 x 2 brick across the 2 x 4 brick has more studs below it when it turns.
    // It keeps its direction in each of the 24 cases.
    for rot in Rot::all() {
        let request = bench.request("brick-1x2", rot, down_to(top + DVec3::new(30.0, 0.0, 0.0)));
        let result = bench.solve(&request);
        assert_eq!(result.pose.rot, rot);
    }
    let turned = bench.request("brick-1x2", rot(1), down_to(top + DVec3::new(30.0, 0.0, 0.0)));
    let result = bench.solve(&turned);
    assert_eq!(brief(&result), (Ok, first.pos + v(30, BRICK, 0), 2));
}

#[test]
fn snp_03_a_tilted_brick_connects_to_a_side_stud() {
    let mut bench = Bench::new();
    bench.put_world("brick-1x1", v(10, GROUND + BRICK, 10));
    let side = bench.put_world("side-stud-1x1", v(10, GROUND + 2 * BRICK, 10));
    // The side stud looks along +Z. Its base is on the side of the brick.
    let stud = side.pos + v(0, -14, 10);
    let cap = stud.as_dvec3() + DVec3::Z * 4.0;
    let aim = ray(cap + DVec3::new(20.0, 30.0, 150.0), cap);
    // An upright brick has no socket for it.
    let upright = bench.auto("brick-1x1", aim);
    assert_ne!(upright.pose.pos.y, stud.y);
    // Tilted, the underside of the brick looks at the stud (PRT-06).
    let tilted = rot(16);
    assert_eq!(tilted.apply(v(0, -1, 0)), v(0, 0, -1));
    let result = bench.solve(&bench.request("brick-1x1", tilted, aim));
    assert_eq!(brief(&result), (Ok, stud + v(0, 0, BRICK), 1));
    assert_eq!(result.pose.rot, tilted);
}

#[test]
fn snp_03_a_side_stud_connects_to_a_socket_on_the_side() {
    let mut bench = Bench::new();
    // A tilted brick in the air. Its socket looks along -Z.
    let high = GROUND + 10 * BRICK;
    let target = bench.put("brick-1x1", v(10, high, 10), rot(16), Frame::World);
    let socket = target.pos + v(0, 0, -BRICK);
    // The side stud of the held brick goes into it.
    let pos = socket - v(0, -14, 10);
    let middle = pos.as_dvec3() - DVec3::Y * 12.0;
    let result = bench.manual("side-stud-1x1", Rot::IDENTITY, at_distance(middle, 6.0), 6.0);
    assert_eq!(brief(&result), (Ok, pos, 1));
    // An upright brick next to a side stud is blocked: the stud has no socket there.
    let mut bench = Bench::new();
    let side = bench.put_world("side-stud-1x1", v(10, GROUND + BRICK, 10));
    let result = bench.auto("brick-1x1", down_to([10.0, GROUND as f64, 30.0]));
    assert_eq!(result.status, Ok);
    assert_ne!(result.pose.pos, side.pos + v(0, 0, 20), "the side stud is in the way");
}

#[test]
fn snp_04_c_01_a_brick_hangs_below_terrain_with_its_studs_up() {
    let mut bench = Bench::new();
    // One block in the air.
    bench.set_cells([v(0, 110, 0)], BlockValue::new(ColorId::GRAY, false));
    let below = DVec3::new(11.0, 110.0 * 8.0, 9.0);
    let result = bench.auto("brick-1x1", ray(below + DVec3::new(15.0, -90.0, 25.0), below));
    // The stud of the brick goes into the underside of the block. The brick is not
    // upside-down.
    assert_eq!(brief(&result), (Ok, v(10, 110 * PLATE, 10), 1));
    assert_eq!(result.pose.rot, Rot::IDENTITY);
    // A brick that is too wide for one block hangs on one stud.
    let result = bench.auto("brick-2x4", ray(below + DVec3::new(15.0, -90.0, 25.0), below));
    assert_eq!((result.status, result.contacts), (Ok, 1));
}

#[test]
fn snp_04_c_01_a_brick_hangs_below_a_brick() {
    let mut bench = Bench::new();
    let high = GROUND + 10 * BRICK;
    let roof = bench.put_world("brick-2x2", v(0, high, 0));
    let under = roof.pos.as_dvec3() + DVec3::new(2.0, -24.0, -3.0);
    let result = bench.auto("brick-2x2", ray(under + DVec3::new(-20.0, -120.0, 30.0), under));
    // 4 studs in 4 sockets, and the tube of the roof between the 4 studs.
    assert_eq!(brief(&result), (Ok, roof.pos - v(0, BRICK, 0), 5));
    assert_eq!(result.pose.rot, Rot::IDENTITY);
}

#[test]
fn snp_05_a_tube_goes_on_one_stud_or_between_four_studs() {
    let mut bench = Bench::new();
    let y = GROUND as f64;
    let on_stud = bench.auto("round-1x1", down_to([10.0, y, 10.0]));
    assert_eq!(brief(&on_stud), (Ok, v(10, GROUND + BRICK, 10), 1));
    let between = bench.auto("round-1x1", down_to([20.0, y, 20.0]));
    assert_eq!(brief(&between), (Ok, v(20, GROUND + BRICK, 20), 1));
    // A square brick has no tube at its center: it cannot go between four studs.
    let square = bench.auto("brick-1x1", down_to([19.0, y, 19.0]));
    assert_eq!(brief(&square), (Ok, v(10, GROUND + BRICK, 10), 1));
}

#[test]
fn snp_05_between_four_needs_all_four_studs() {
    let mut bench = Bench::new();
    // One of the four blocks is a tile.
    bench.set_cells([v(0, 95, 0)], BlockValue::new(ColorId::GRAY, true));
    let result = bench.auto("round-1x1", down_to([20.0, GROUND as f64, 20.0]));
    assert_eq!((result.status, result.contacts), (Ok, 1));
    assert_ne!(result.pose.pos, v(20, GROUND + BRICK, 20));
    let on_a_stud =
        [v(30, GROUND + BRICK, 10), v(10, GROUND + BRICK, 30), v(30, GROUND + BRICK, 30)];
    assert!(on_a_stud.contains(&result.pose.pos));
}

#[test]
fn snp_05_four_studs_of_a_hanging_brick_go_around_a_tube() {
    let mut bench = Bench::new();
    let high = GROUND + 10 * BRICK;
    let round = bench.put_world("round-1x1", v(0, high, 0));
    let under = round.pos.as_dvec3() - DVec3::Y * 24.0;
    let result = bench.auto("plate-2x2", ray(under + DVec3::new(-10.0, -120.0, 20.0), under));
    assert_eq!(brief(&result), (Ok, round.pos - v(0, BRICK, 0), 1));
}

#[test]
fn snp_06_the_center_of_a_2_x_2_brick_goes_on_a_stud_that_stands_alone() {
    let mut bench = Bench::new();
    // A jumper plate has one stud in its center.
    let jumper = bench.put_world("jumper-1x2", v(20, GROUND + PLATE, 10));
    let result = bench.auto("brick-2x2", down_to(jumper.pos.as_dvec3()));
    assert_eq!(brief(&result), (Ok, jumper.pos + v(0, BRICK, 0), 1));
}

#[test]
fn g_14_a_2_x_2_brick_uses_its_corner_sockets_when_other_studs_are_near() {
    let mut bench = Bench::new();
    let base = bench.put_world("brick-2x4", v(0, GROUND + BRICK, 0));
    // Exactly at one stud of the 2 x 4 brick. The center socket would fit, but the
    // studs around it are below the walls of the held brick.
    let stud = base.pos + v(-30, 0, -10);
    let result = bench.auto("brick-2x2", down_to(stud.as_dvec3()));
    // The corner sockets take 4 studs, and the tube goes between them.
    assert_eq!(brief(&result), (Ok, base.pos + v(-20, BRICK, 0), 5));
    // Two studs: the brick uses as many studs as there are.
    let mut bench = Bench::new();
    let high = GROUND + 10 * BRICK;
    let plate = bench.put_world("plate-1x2", v(0, high, 0));
    let stud = plate.pos + v(-10, 0, 0);
    let result = bench.manual(
        "brick-2x2",
        Rot::IDENTITY,
        at_distance(stud.as_dvec3() + DVec3::Y * 12.0, 7.0),
        7.0,
    );
    assert_eq!((result.status, result.contacts), (Ok, 2));
    assert_eq!(result.pose.pos.x, plate.pos.x);
}

#[test]
fn jumper_offsets_put_a_brick_half_a_stud_off_the_grid() {
    let mut bench = Bench::new();
    let jumper = bench.put_world("jumper-1x2", v(20, GROUND + PLATE, 10));
    let result = bench.auto("brick-1x1", down_to(jumper.pos.as_dvec3()));
    // The studs of the ground have x = 10 and x = 30. The brick is between them.
    assert_eq!(brief(&result), (Ok, v(20, GROUND + PLATE + BRICK, 10), 1));
    let brick = bench.place("brick-1x1", &result);
    // The next brick continues on the grid of the brick below it, not on a world grid.
    let result = bench.auto("brick-1x1", down_to(brick.pos.as_dvec3()));
    assert_eq!(brief(&result), (Ok, brick.pos + v(0, BRICK, 0), 1));
    // A 1 x 2 plate on the jumper stud is half a stud off along its length.
    let result =
        bench.auto("plate-1x2", down_to(brick.pos.as_dvec3() + DVec3::new(4.0, 24.0, 0.0)));
    assert_eq!(result.status, Ok);
    assert_eq!((result.pose.pos.x - jumper.pos.x).abs(), 10);
}

#[test]
fn snp_07_a_long_brick_holds_on_its_end_studs() {
    let mut bench = Bench::new();
    let base = bench.put_world("brick-2x4", v(0, GROUND + BRICK, 0));
    // Automatic snap near the outer studs: the brick hangs over by half its length.
    let outer = base.pos.as_dvec3() + DVec3::new(-38.0, 0.0, -1.0);
    let result = bench.auto("brick-2x4", down_to(outer));
    assert_eq!(brief(&result), (Ok, base.pos + v(-40, BRICK, 0), 5));
    // Manual snap: only the two studs at the end hold the brick.
    let pos = base.pos + v(-60, BRICK, 0);
    let middle = pos.as_dvec3() - DVec3::Y * 12.0;
    let result = bench.manual("brick-2x4", Rot::IDENTITY, at_distance(middle, 9.0), 9.0);
    assert_eq!(brief(&result), (Ok, pos, 2));
    // One stud is sufficient (NON-03).
    let mut bench = Bench::new();
    for level in 1..=3 {
        bench.put_world("brick-1x1", v(10, GROUND + level * BRICK, 10));
    }
    let pos = v(40, GROUND + 4 * BRICK, 20);
    let middle = pos.as_dvec3() - DVec3::Y * 12.0;
    let result = bench.manual("brick-2x4", Rot::IDENTITY, at_distance(middle, 9.0), 9.0);
    assert_eq!(brief(&result), (Ok, pos, 1));
}

/// Moves the crosshair in steps of 2 LDU along -X at the height `y`, as a player does,
/// and returns each new position of the ghost with the x of the crosshair.
fn slide(bench: &mut Bench, y: i32, from: i32, to: i32) -> Vec<(i32, IVec3)> {
    let mut seen: Vec<(i32, IVec3)> = Vec::new();
    let mut previous = None;
    for x in (to..=from).rev().step_by(2) {
        let ray = down_to([f64::from(x), f64::from(y), 0.0]);
        let request = SnapRequest { previous, ..bench.request("brick-2x4", Rot::IDENTITY, ray) };
        let result = bench.solve(&request);
        assert_eq!(result.status, Ok, "crosshair at x = {x}");
        if seen.last().is_none_or(|last| last.1 != result.pose.pos) {
            seen.push((x, result.pose.pos));
        }
        previous = Some(result.pose);
    }
    seen
}

#[test]
fn snp_07_automatic_snap_follows_the_crosshair_past_the_edge_of_a_tower() {
    let mut bench = Bench::new();
    for level in 1..=4 {
        bench.put_world("brick-2x4", v(0, GROUND + level * BRICK, 0));
    }
    let top = GROUND + 4 * BRICK;
    // From the middle of the tower to 9 studs past its edge at x = -40.
    let seen = slide(&mut bench, top, 0, -220);
    let positions: Vec<IVec3> = seen.iter().map(|step| step.1).collect();
    let on_top = |x: i32| v(x, top + BRICK, 0);
    // The brick goes out stud by stud. At x = -60 only its two end studs hold it.
    assert_eq!(positions[..4], [on_top(0), on_top(-20), on_top(-40), on_top(-60)]);
    // It stays there until the crosshair is 2.5 studs past its middle. Then it goes
    // to the ground below the crosshair.
    let (x, ground) = seen[4];
    assert!((-114..=-108).contains(&x), "the brick left the tower at x = {x}");
    assert_eq!(ground.y, GROUND + BRICK);
    assert!(positions[4..].iter().all(|pos| pos.y == GROUND + BRICK));

    // A crosshair that comes from a different place points at the ground: the ghost
    // does not jump up to the tower.
    let past = down_to([-70.0, f64::from(top), 0.0]);
    assert_eq!(bench.auto("brick-2x4", past).pose.pos.y, GROUND + BRICK);
    let on_ground =
        SnapPose { frame: Frame::World, pos: v(-140, GROUND + BRICK, 0), rot: Rot::IDENTITY };
    let request = SnapRequest {
        previous: Some(on_ground),
        ..bench.request("brick-2x4", Rot::IDENTITY, past)
    };
    assert_eq!(bench.solve(&request).pose.pos.y, GROUND + BRICK);
}

#[test]
fn snp_07_c_03_past_the_edge_an_object_below_the_crosshair_wins() {
    let mut bench = Bench::new();
    for level in 1..=4 {
        bench.put_world("brick-2x4", v(0, GROUND + level * BRICK, 0));
    }
    let top = GROUND + 4 * BRICK;
    // An object of one brick is beside the tower, 3 brick heights below its top.
    bench.put("brick-2x4", v(0, BRICK, 0), Rot::IDENTITY, Frame::Studio);
    let beside = DVec3::new(-80.0, f64::from(GROUND), 0.0);
    let object = bench.world.spawn_studio(beside, DQuat::IDENTITY).unwrap();
    let on_tower = bench.auto("brick-2x4", down_to([0.0, f64::from(top), 0.0]));
    assert_eq!(on_tower.pose.pos, v(0, top + BRICK, 0));
    // The ray goes through the plane of the tower top and then hits the object. The
    // player points at the object, so the brick goes there.
    let request = SnapRequest {
        previous: Some(on_tower.pose),
        ..bench.request("brick-2x4", Rot::IDENTITY, down_to([-70.0, f64::from(top), 0.0]))
    };
    let result = bench.solve(&request);
    assert_eq!((result.status, result.pose.frame), (Ok, Frame::Object(object.id)));
}

#[test]
fn snp_07_past_the_edge_of_a_low_step_the_brick_goes_down_at_once() {
    let mut bench = Bench::new();
    bench.put_world("brick-2x4", v(0, GROUND + BRICK, 0));
    let seen = slide(&mut bench, GROUND + BRICK, 0, -120);
    let down = seen.iter().find(|step| step.1.y == GROUND + BRICK).expect("a pose on the ground");
    // The edge is at x = -40. The pose on the ground is near, so it wins as soon as
    // it is nearer to the crosshair than the pose on the step.
    assert!((-56..=-40).contains(&down.0), "the brick went down at x = {}", down.0);
}

#[test]
fn snp_07_a_brick_below_a_roof_follows_the_crosshair_past_its_edge() {
    let mut bench = Bench::new();
    // A roof high in the air. The player is below it and looks up.
    let roof = bench.put_world("brick-2x4", v(0, GROUND + 12 * BRICK, 0));
    let below = roof.pos.y - BRICK;
    let eye = DVec3::new(20.0, f64::from(GROUND + 2 * BRICK), 30.0);
    let mut previous = None;
    let mut last = IVec3::ZERO;
    for x in (-90..=0).rev().step_by(2) {
        let request = SnapRequest {
            previous,
            ..bench.request(
                "brick-2x4",
                Rot::IDENTITY,
                ray(eye, [f64::from(x), f64::from(below), 0.0]),
            )
        };
        let result = bench.solve(&request);
        if result.status != Ok {
            break;
        }
        (previous, last) = (Some(result.pose), result.pose.pos);
    }
    // C-01: the brick hangs with its studs up. Its two end studs are in the roof.
    assert_eq!(last, v(-60, below, 0));
}

#[test]
fn snp_08_bricks_snap_to_bricks_in_all_24_directions() {
    for turn in Rot::all() {
        let mut bench = Bench::new();
        // A brick in the air in this direction. Its studs look along `up`.
        let origin = v(0, GROUND + 20 * BRICK, 0);
        let base = bench.put("brick-2x2", origin, turn, Frame::World);
        let up = turn.apply(v(0, 1, 0));
        // The same direction goes on its studs.
        let onto = (base.pos + up * (BRICK / 2)).as_dvec3();
        let result = bench.manual("brick-2x2", turn, at_distance(onto, 10.0), 10.0);
        assert_eq!(brief(&result), (Ok, base.pos + up * BRICK, 5), "{turn:?}");
        // And below it: its studs go into the sockets of the base.
        let below = (base.pos - up * (BRICK + BRICK / 2)).as_dvec3();
        let result = bench.manual("brick-2x2", turn, at_distance(below, 10.0), 10.0);
        assert_eq!(brief(&result), (Ok, base.pos - up * BRICK, 5), "{turn:?}");
        // The opposite direction has studs against studs: no connection.
        let flipped = Rot::all().find(|r| r.apply(v(0, 1, 0)) == -up).unwrap();
        let result = bench.manual("brick-2x2", flipped, at_distance(onto, 10.0), 10.0);
        assert_ne!(result.status, Ok, "{turn:?}");
    }
}

#[test]
fn prt_03_a_brick_that_does_not_fit_is_blocked() {
    let mut bench = Bench::new();
    // A shaft of 1 x 1 cells, 10 plates deep.
    bench.set_cells((86..96).map(|y| v(0, y, 0)), BlockValue::EMPTY);
    let bottom = DVec3::new(10.0, 86.0 * 8.0, 10.0);
    let into = ray(bottom + DVec3::new(0.5, 300.0, 0.5), bottom);
    let fits = bench.auto("brick-1x1", into);
    assert_eq!(brief(&fits), (Ok, v(10, 86 * PLATE + BRICK, 10), 1));
    let wide = bench.auto("brick-2x4", into);
    assert_eq!(wide.status, Blocked);
    assert!(wide.contacts >= 1);
    assert_eq!(wide.pose.pos.y, 86 * PLATE + BRICK, "the ghost shows where it is blocked");
}

#[test]
fn prt_03_a_brick_does_not_go_into_a_brick() {
    let mut bench = Bench::new();
    let wall = bench.put_world("brick-2x4", v(0, GROUND + BRICK, 0));
    bench.put_world("brick-2x4", v(0, GROUND + 2 * BRICK, 0));
    // Next to the wall on the ground. The nearest free pose touches the wall.
    let result = bench.auto("brick-2x2", down_to([44.0, GROUND as f64, 0.0]));
    assert_eq!(brief(&result), (Ok, wall.pos + v(60, 0, 0), 5));
}
