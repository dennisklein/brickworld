//! Automatic snap when the crosshair is on a surface that has no connection: the brick
//! goes to a pose beside that surface that the player can see.

mod common;

use brick_core::glam::DVec3;
use brick_core::math::Ray;
use brick_core::snap::SnapStatus::{NoConnection, Ok};
use brick_core::units::{BRICK, PLATE};
use common::*;

/// A wall of 1 x 2 bricks: its studs are at x = 10 and x = 30, z = 10, and its front
/// face is at z = 20.
fn wall(bench: &mut Bench, layers: i32) {
    for layer in 1..=layers {
        bench.put_world("brick-1x2", v(20, GROUND + layer * BRICK, 10));
    }
}

/// A ray from a player who stands in front of the wall, lower than 3 bricks, to a
/// point on the front face at this height above the ground.
fn at_face(height: i32) -> Ray {
    let eye = DVec3::new(20.0, f64::from(GROUND + 60), 260.0);
    ray(eye, DVec3::new(23.0, f64::from(GROUND + height) + 0.5, 20.0))
}

#[test]
fn snp_09_a_brick_goes_on_a_wall_from_the_face_near_its_top() {
    let mut bench = Bench::new();
    wall(&mut bench, 5);
    let (top, ground) = (v(30, GROUND + 6 * BRICK, 10), v(30, GROUND + BRICK, 30));
    // The player cannot see the top of the wall. The face near the top gives it.
    for height in [5 * BRICK - 2, 5 * BRICK - 15, 4 * BRICK - 5] {
        assert_eq!(brief(&bench.auto("brick-1x1", at_face(height))), (Ok, top, 1), "{height}");
    }
    // The face near the ground gives the ground in front of the wall.
    for height in [2, BRICK, 2 * BRICK] {
        assert_eq!(brief(&bench.auto("brick-1x1", at_face(height))), (Ok, ground, 1), "{height}");
    }
    // Between them no pose is near. The ghost is on the face, not in the wall.
    let middle = bench.auto("brick-1x1", at_face(3 * BRICK));
    assert_eq!((middle.status, middle.pose.pos.z), (NoConnection, 30));
}

#[test]
fn snp_09_the_nearer_one_of_the_top_and_the_ground_wins_at_a_low_wall() {
    let mut bench = Bench::new();
    wall(&mut bench, 2);
    let (top, ground) = (v(30, GROUND + 3 * BRICK, 10), v(30, GROUND + BRICK, 30));
    assert_eq!(brief(&bench.auto("brick-1x1", at_face(2 * BRICK - 3))), (Ok, top, 1));
    assert_eq!(brief(&bench.auto("brick-1x1", at_face(BRICK))), (Ok, ground, 1));
}

#[test]
fn snp_02_a_stud_in_a_socket_gives_no_pose_in_the_wall() {
    let mut bench = Bench::new();
    wall(&mut bench, 5);
    // A brick 2 x 4 can reach the studs between the layers of the wall. They are not
    // open, so the ghost does not show in the wall with "Blocked".
    let result = bench.auto("brick-2x4", at_face(3 * BRICK));
    assert_eq!((result.status, result.pose.pos.z, result.contacts), (NoConnection, 40, 0));
}

#[test]
fn snp_09_a_brick_does_not_hang_below_the_thing_that_the_crosshair_is_on() {
    let mut bench = Bench::new();
    // A tile in the air: no stud on its top, and sockets below.
    let tile = bench.put_world("tile-1x2", v(20, GROUND + 10 * BRICK, 10));
    let top = tile.pos.as_dvec3() + DVec3::new(-8.0, 0.0, 3.0);
    // From the side and from above, the player sees a brick that hangs below the
    // tile. But the crosshair is on the top of the tile, and that brick is behind it.
    for eye in [DVec3::new(-8.0, 40.0, 300.0), DVec3::new(0.0, 300.0, 0.0)] {
        let result = bench.auto("brick-1x1", ray(top + eye, top));
        assert_eq!((result.status, result.contacts), (NoConnection, 0), "{eye}");
    }
    // The crosshair on the lower side gives that brick (SNP-04).
    let below = tile.pos + v(-10, -PLATE, 0);
    let up = ray(top - DVec3::new(0.0, 120.0, 40.0), top - DVec3::Y * f64::from(PLATE));
    assert_eq!(brief(&bench.auto("brick-1x1", up)), (Ok, below, 1));
}

#[test]
fn snp_09_a_wall_hides_a_pose_behind_it() {
    let mut bench = Bench::new();
    // Two walls with a gap of 1 stud between them. The wall in front is higher.
    wall(&mut bench, 5);
    for layer in 1..=4 {
        bench.put_world("brick-1x2", v(20, GROUND + layer * BRICK, -30));
    }
    // The crosshair is on the back of the high wall, near the ground. The ground in
    // the gap is in front of that face: a brick 1 x 1 goes there.
    let eye = DVec3::new(20.0, f64::from(GROUND + 400), -70.0);
    let in_gap = bench.auto("brick-1x1", ray(eye, DVec3::new(23.0, f64::from(GROUND + 30), 0.0)));
    assert_eq!(brief(&in_gap), (Ok, v(30, GROUND + BRICK, -10), 1));
    // From the front, the high wall hides the gap and the low wall: no pose there.
    let hidden = bench.auto("brick-1x1", at_face(4 * BRICK - 20));
    assert_eq!(hidden.status, NoConnection);
}
