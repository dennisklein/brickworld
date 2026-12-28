//! Units, axes and world limits. This file is the single source for these numbers.
//!
//! LENGTH. The game uses the LDraw unit (LDU) for all lengths: brick shapes, brick
//! positions, terrain, camera and render space. One stud is 20 LDU wide. One plate is
//! 8 LDU high. Brick positions are integers ([`glam::IVec3`]), so a tower never drifts.
//! Positions that can have fractions, such as the camera and the pose of an object,
//! are [`glam::DVec3`], because the world has no horizontal limit and 32-bit numbers
//! become inexact far from the origin. Names that end in `_STUDS`, `_PLATES` or
//! `_CHUNKS` use those units instead of LDU.
//!
//! AXES. Right-handed, +Y is up. +X is east and +Z is south.
//! LDraw files are right-handed with -Y up. The brick pack build converts each point
//! (x, y, z) of an LDraw file to (x, -y, -z). A brick keeps its LDraw origin.
//! For a usual brick the origin is the center of the top of its body, below the studs.
//!
//! TERRAIN. A terrain block fills one cell. The cell (cx, cy, cz) fills the box from
//! (cx * 20, cy * 8, cz * 20) to ((cx + 1) * 20, (cy + 1) * 8, (cz + 1) * 20).
//! cy goes from 0 to `WORLD_HEIGHT_PLATES - 1`. The stud of a block is at the center of
//! its top face, so a stud center has x and z of the form 20 * n + 10.
//!
//! ANGLES. Radians, counter-clockwise about the axis when you look against the axis
//! (right-hand rule). Yaw 0 looks along -Z. A positive pitch looks up.

/// Stud pitch: the width of a 1 x 1 brick.
pub const STUD: i32 = 20;
/// Height of a plate and of a terrain block.
pub const PLATE: i32 = 8;
/// Height of a brick: 3 plates.
pub const BRICK: i32 = 3 * PLATE;
/// Half a stud: the offset of a jumper plate.
pub const HALF_STUD: i32 = STUD / 2;

/// Radius of a stud and of the hole that receives it.
pub const STUD_RADIUS: i32 = 6;
/// Height of a stud.
pub const STUD_HEIGHT: i32 = 4;
/// Outer radius of an underside tube. It fits between four studs.
pub const TUBE_RADIUS: i32 = 8;

/// WLD-03: total height of the world in plates.
pub const WORLD_HEIGHT_PLATES: i32 = 384;
/// WLD-03: the usual ground level in plates above the bottom.
pub const GROUND_LEVEL_PLATES: i32 = 96;
/// G-17: the camera and objects stop this far above and below the world.
pub const FLIGHT_MARGIN_PLATES: i32 = 100;

/// G-16: a chunk is a column of 32 x 32 studs with the full world height.
pub const CHUNK_STUDS: i32 = 32;
/// UI-03: the smallest render distance in chunks.
pub const RENDER_DISTANCE_MIN: u32 = 2;
/// UI-03: the largest render distance in chunks.
pub const RENDER_DISTANCE_MAX: u32 = 16;
/// UI-03: the render distance of a new player in chunks.
pub const RENDER_DISTANCE_DEFAULT: u32 = 8;

/// TER-03 and G-13: reach of all tools that point at something.
pub const REACH_STUDS: i32 = 140;
/// TER-03: reach of the Terrain tool up and down.
pub const TERRAIN_REACH_VERTICAL_PLATES: i32 = 144;
/// TER-10 and G-11: the largest number of blocks in one drag.
pub const DRAG_BLOCK_LIMIT: usize = 80_000;

/// SNP-10: the smallest manual snap distance in studs.
pub const SNAP_DISTANCE_MIN_STUDS: f64 = 0.5;
/// SNP-10: the largest manual snap distance in studs.
pub const SNAP_DISTANCE_MAX_STUDS: f64 = 64.0;
/// SNP-10: one step of the mouse wheel in studs.
pub const SNAP_WHEEL_STEP_STUDS: f64 = 0.5;
/// SNP-10: one step of the keys in studs.
pub const SNAP_KEY_STEP_STUDS: f64 = 0.25;

/// G-23 and REM-07: flight speed of the camera and of objects, in studs per second.
pub const FLY_SPEED_STUDS: f64 = 20.0;
/// G-23: the fast flight speed, in studs per second.
pub const FLY_FAST_SPEED_STUDS: f64 = 80.0;
/// CAM-04: vertical field of view in degrees.
pub const FIELD_OF_VIEW_DEGREES: f32 = 70.0;

/// G-22: the frame rate target.
pub const TARGET_FPS: u32 = 60;
/// G-22: the number of bricks at which the frame rate target applies.
pub const TARGET_BRICK_COUNT: usize = 5000;

/// G-26 and G-09: time to hold a key or button for an action that removes much work.
pub const HOLD_TO_CONFIRM_SECONDS: f64 = 1.0;
/// B-06: delay between a change and the automatic save.
pub const AUTOSAVE_DELAY_SECONDS: f64 = 2.0;
/// G-18: number of recently used bricks in the top row of the brick picker.
pub const RECENT_BRICK_COUNT: usize = 8;
