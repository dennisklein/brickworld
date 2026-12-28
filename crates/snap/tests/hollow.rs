//! Studs below a brick that have no socket: they have room in the hollow side of the
//! brick, but not in the wall around a socket and not in a side without sockets.

mod common;

use brick_core::glam::{DVec3, IVec3};
use brick_core::math::Aabb;
use brick_core::pack::{BrickPack, Connector, ConnectorKind};
use brick_core::rot::{Axis, Rot};
use brick_core::snap::SnapStatus::{Blocked, Ok};
use brick_core::units::{BRICK, PLATE, STUD, STUD_HEIGHT};
use common::*;

/// The height of the dish.
const DISH: i32 = 2 * PLATE;

/// A bench that also has a dish of 4 x 4 studs, as the LDraw part 3960: a wide body,
/// one stud on its top and only one socket, in the center of its hollow side.
fn bench_with_dish() -> Bench {
    let mut bench = Bench::new();
    let mut bricks = bench.pack.bricks().to_vec();
    let mut dish = bricks[bench.part("plate-2x2").0 as usize].clone();
    dish.id = "fixture:dish-4x4".to_string();
    let half = IVec3::new(2 * STUD, 0, 2 * STUD);
    dish.collision = vec![Aabb::from_ints(-half - IVec3::Y * DISH, half)];
    dish.bounds = Aabb::from_ints(-half - IVec3::Y * DISH, half + IVec3::Y * STUD_HEIGHT);
    dish.connectors = vec![
        Connector { kind: ConnectorKind::Stud, pos: IVec3::ZERO, dir: Axis::PY },
        Connector { kind: ConnectorKind::Socket, pos: IVec3::new(0, -DISH, 0), dir: Axis::NY },
    ];
    bricks.push(dish);
    bench.pack = BrickPack::new(bricks);
    bench
}

#[test]
fn prt_03_a_brick_with_one_socket_goes_on_a_field_of_studs() {
    let mut bench = bench_with_dish();
    // On terrain: 12 more studs are below the dish. They are in its hollow side.
    let result = bench.auto("dish-4x4", down_to(v(10, GROUND, 10).as_dvec3()));
    assert_eq!(brief(&result), (Ok, v(10, GROUND + DISH, 10), 1));
    // On one stud of a brick, with the other 7 studs below it.
    let base = bench.put_world("brick-2x4", v(200, GROUND + BRICK, 0));
    let stud = base.pos + v(-10, 0, 10);
    let result = bench.auto("dish-4x4", down_to(stud.as_dvec3()));
    assert_eq!(brief(&result), (Ok, stud + v(0, DISH, 0), 1));
}

#[test]
fn prt_03_a_stud_off_the_grid_of_the_sockets_has_no_room() {
    let mut bench = bench_with_dish();
    let brick = bench.put_world("brick-1x1", v(10, GROUND + BRICK, 10));
    // The stud of the jumper is at the same height, 1.5 studs from the stud of the
    // brick. Below a real brick, a wall can be there.
    let jumper = bench.put_world("jumper-1x2", v(40, GROUND + BRICK, 10));
    let on_brick = bench.auto("dish-4x4", down_to(brick.pos.as_dvec3()));
    assert_eq!(brief(&on_brick), (Blocked, brick.pos + v(0, DISH, 0), 1));
    let on_jumper = bench.auto("dish-4x4", down_to(jumper.pos.as_dvec3()));
    assert_eq!(brief(&on_jumper), (Blocked, jumper.pos + v(0, DISH, 0), 1));
}

#[test]
fn c_01_a_brick_hangs_below_a_brick_with_one_socket() {
    let mut bench = bench_with_dish();
    let dish = bench.put_world("dish-4x4", v(0, GROUND + 10 * BRICK, 0));
    // One stud of the 2 x 2 brick is in the socket. The other three are in the hollow
    // side of the dish.
    let pos = dish.pos + v(-10, -DISH, -10);
    let middle = pos.as_dvec3() - DVec3::Y * 12.0;
    let result = bench.manual("brick-2x2", Rot::IDENTITY, at_distance(middle, 8.0), 8.0);
    assert_eq!(brief(&result), (Ok, pos, 1));
}

#[test]
fn g_14_a_stud_in_the_wall_around_a_socket_blocks_the_brick() {
    let mut bench = Bench::new();
    // The studs of the plate are at x = 10 and x = 30. The stud of the jumper is at
    // x = 60, half a stud off that grid.
    let plate = bench.put_world("plate-1x2", v(20, GROUND + PLATE, 10));
    bench.put_world("jumper-1x2", v(60, GROUND + PLATE, 10));
    // At x = 40 the brick has the stud at x = 30 in a socket, but the stud of the
    // jumper is below its end wall. At x = 50 it is the other way round. So the
    // brick goes on the two studs of the plate.
    let aim = v(40, GROUND + PLATE + BRICK, 10).as_dvec3() - DVec3::Y * 12.0;
    let result = bench.manual("brick-1x2", Rot::IDENTITY, at_distance(aim, 8.0), 8.0);
    assert_eq!(brief(&result), (Ok, plate.pos + v(0, BRICK, 0), 2));
}

#[test]
fn prt_03_a_brick_on_its_side_does_not_go_into_studs() {
    let mut bench = Bench::new();
    let side = bench.put_world("side-stud-1x1", v(10, GROUND + BRICK, 10));
    let stud = side.pos + v(0, -14, 10);
    let cap = stud.as_dvec3() + DVec3::Z * 4.0;
    let aim = ray(cap + DVec3::new(20.0, 30.0, 150.0), cap);
    // The tilted brick fits the side stud, but its side would lie in the stud of the
    // ground at z = 30. That side has no sockets, so it is solid.
    let result = bench.solve(&bench.request("brick-1x1", rot(16), aim));
    assert_eq!(brief(&result), (Blocked, stud + v(0, 0, BRICK), 1));
}
