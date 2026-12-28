//! G-22: the engine stays fast with 5,000 bricks.

mod common;

use brick_core::glam::DVec3;
use brick_core::rot::Rot;
use brick_core::snap::{SnapRequest, SnapSpace, SnapStatus};
use brick_core::units::{BRICK, TARGET_BRICK_COUNT};
use common::*;
use std::time::Instant;

/// A block of 2 x 4 bricks, 5 layers high, in a running bond.
fn city(bench: &mut Bench) -> i32 {
    let layers = 5;
    for layer in 0..layers {
        for i in 0..25 {
            for k in 0..40 {
                let pos = v(i * 80 + (layer % 2) * 40, GROUND + (layer + 1) * BRICK, k * 40);
                bench.put_world("brick-2x4", pos);
            }
        }
    }
    assert_eq!(bench.world.player_brick_count(), TARGET_BRICK_COUNT);
    GROUND + layers * BRICK
}

#[test]
fn g_22_a_frame_of_the_brick_tool_is_fast_with_5000_bricks() {
    let mut bench = Bench::new();
    let top = f64::from(city(&mut bench));
    // The first question reads all 5,000 bricks.
    let start = Instant::now();
    assert!(bench.box_hits_brick(v(0, GROUND, 0), v(20, GROUND + 8, 20)));
    let build = start.elapsed();

    // The crosshair moves across the top of the city. Each frame asks for the pose
    // of the held brick and for the brick below the crosshair.
    let frames = 300;
    let mut previous = None;
    let mut poses = Vec::new();
    let start = Instant::now();
    for frame in 0..frames {
        let at = DVec3::new(200.0 + f64::from(frame) * 3.7, top, 300.0 + f64::from(frame) * 2.3);
        let aim = down_to(at);
        let request = SnapRequest { previous, ..bench.request("brick-2x4", Rot::IDENTITY, aim) };
        let result = bench.solve(&request);
        assert_eq!(result.status, SnapStatus::Ok);
        assert_eq!(result.pose.pos.y, city_top(top));
        previous = Some(result.pose);
        poses.push(result.pose.pos);
        assert!(bench.raycast(&aim, 2800.0, SnapSpace::World).is_some());
    }
    let per_frame = start.elapsed() / frames as u32;
    poses.dedup();
    assert!(poses.len() > 30 && poses.len() < 120, "{} poses", poses.len());

    println!("index of 5,000 bricks: {build:?}, one frame: {per_frame:?}");
    // A frame at 60 FPS has 16 ms. A release build must use only a small part of
    // them. A debug build is much slower, and it must only stay in the frame.
    let limit = if cfg!(debug_assertions) { 16_000 } else { 2_000 };
    assert!(per_frame.as_micros() < limit, "one frame took {per_frame:?}");
    assert!(build.as_millis() < 2000, "the index took {build:?}");
}

fn city_top(top: f64) -> i32 {
    top as i32 + BRICK
}
