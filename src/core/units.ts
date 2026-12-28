/**
 * Units, axes and world limits. This file is the single source for these numbers.
 *
 * LENGTH. The game uses the LDraw unit (LDU) for all lengths: brick shapes, brick
 * positions, terrain, camera and render space. One stud is 20 LDU wide. One plate is
 * 8 LDU high. Brick positions in the world are integers, so a tower never drifts.
 * Names that end in `Studs`, `Plates` or `Chunks` use those units instead.
 *
 * AXES. Right-handed, +Y is up. +X is east and +Z is south.
 * LDraw files are right-handed with -Y up. The brick pack build converts each point
 * (x, y, z) of an LDraw file to (x, -y, -z). A brick keeps its LDraw origin.
 * For a usual brick the origin is the center of the top of its body, below the studs.
 *
 * TERRAIN. A terrain block fills one cell. The cell (cx, cy, cz) fills the box from
 * (cx * 20, cy * 8, cz * 20) to ((cx + 1) * 20, (cy + 1) * 8, (cz + 1) * 20).
 * cy goes from 0 to WORLD_HEIGHT_PLATES - 1. The stud of a block is at the center of
 * its top face, so a stud center has x and z of the form 20 * n + 10.
 *
 * ANGLES. Radians, counter-clockwise about the axis when you look against the axis
 * (right-hand rule). Yaw 0 looks along -Z. A positive pitch looks up.
 */

/** Stud pitch: the width of a 1 x 1 brick. */
export const STUD = 20;
/** Height of a plate and of a terrain block. */
export const PLATE = 8;
/** Height of a brick: 3 plates. */
export const BRICK = 3 * PLATE;
export const HALF_STUD = STUD / 2;

/** Radius and height of a stud, and the radius of the hole that receives it. */
export const STUD_RADIUS = 6;
export const STUD_HEIGHT = 4;
/** Outer radius of an underside tube. It fits between four studs. */
export const TUBE_RADIUS = 8;

/** WLD-03: total height of the world in plates, and the usual ground level. */
export const WORLD_HEIGHT_PLATES = 384;
export const GROUND_LEVEL_PLATES = 96;
/** G-17: the camera and objects stop this far above and below the world. */
export const FLIGHT_MARGIN_PLATES = 100;

/** G-16: a chunk is a column of 32 x 32 studs with the full world height. */
export const CHUNK_STUDS = 32;
/** UI-03: render distance in chunks. */
export const RENDER_DISTANCE_MIN = 2;
export const RENDER_DISTANCE_MAX = 16;
export const RENDER_DISTANCE_DEFAULT = 8;

/** TER-03 and G-13: reach of all tools that point at something. */
export const REACH_STUDS = 140;
export const TERRAIN_REACH_VERTICAL_PLATES = 144;
/** TER-10 and G-11: the largest number of blocks in one drag. */
export const DRAG_BLOCK_LIMIT = 80_000;

/** SNP-10: manual snap distance in studs. */
export const SNAP_DISTANCE_MIN_STUDS = 0.5;
export const SNAP_DISTANCE_MAX_STUDS = 64;
export const SNAP_WHEEL_STEP_STUDS = 0.5;
export const SNAP_KEY_STEP_STUDS = 0.25;

/** G-23 and REM-07: flight speed of the camera and of objects, in studs per second. */
export const FLY_SPEED_STUDS = 20;
export const FLY_FAST_SPEED_STUDS = 80;
/** CAM-04: vertical field of view in degrees. */
export const FIELD_OF_VIEW_DEGREES = 70;

/** G-22: the performance target. */
export const TARGET_FPS = 60;
export const TARGET_BRICK_COUNT = 5000;

/** G-26 and G-09: time to hold a key or button for an action that removes much work. */
export const HOLD_TO_CONFIRM_SECONDS = 1;
/** B-06: delay between a change and the automatic save. */
export const AUTOSAVE_DELAY_SECONDS = 2;
/** G-18: number of recently used bricks in the top row of the brick picker. */
export const RECENT_BRICK_COUNT = 8;

export const studsToLdu = (studs: number): number => studs * STUD;
export const platesToLdu = (plates: number): number => plates * PLATE;
export const lduToStuds = (ldu: number): number => ldu / STUD;
export const lduToPlates = (ldu: number): number => ldu / PLATE;
