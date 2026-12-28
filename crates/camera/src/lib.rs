//! Camera. Moves the camera: free flight in the world and the orbit in the studio (CAM, OBJ-03).
//!
//! This file is a stub: it has the functions that `brickgame` calls, and they do
//! nothing. The thread of this module replaces their bodies and keeps their names
//! and types. See `CLAUDE.md` for the rules.

use brick_core::camera::{CameraPose, CameraRig};
use brick_core::null::FixedCamera;

/// Makes the camera at this pose.
///
/// STUB: a camera that does not move.
pub fn create_camera(start: CameraPose) -> Box<dyn CameraRig> {
    Box::new(FixedCamera::new(start))
}
