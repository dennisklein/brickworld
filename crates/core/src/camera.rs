//! The camera contract. The `brick-camera` crate implements it.
//!
//! The rig has one fly camera for the world (CAM-01) and one for the studio (OBJ-03).
//! It moves the camera of the active place from the input, and it does nothing during
//! remote control: there the remote control module sets the pose each frame (REM-03).

use crate::input::InputState;
use crate::math::Ray;
use crate::state::GameState;
use crate::terrain::Terrain;
use crate::units::{FLIGHT_MARGIN_PLATES, PLATE, WORLD_HEIGHT_PLATES};
use glam::DVec3;

/// Where a camera is and where it looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraPose {
    /// Position in LDU.
    pub pos: DVec3,
    /// Radians. 0 looks along -Z. Positive turns to the left.
    pub yaw: f64,
    /// Radians. 0 is level. Positive looks up. CAM-03 limits it.
    pub pitch: f64,
}

impl CameraPose {
    /// The unit vector along which the pose looks.
    pub fn direction(&self) -> DVec3 {
        let level = self.pitch.cos();
        DVec3::new(-self.yaw.sin() * level, self.pitch.sin(), -self.yaw.cos() * level)
    }

    /// The ray through the crosshair at the screen center.
    pub fn aim_ray(&self) -> Ray {
        Ray { origin: self.pos, dir: self.direction() }
    }
}

/// G-17: the lowest y of the camera and of objects, in LDU.
pub const FLIGHT_MIN_Y: f64 = -(FLIGHT_MARGIN_PLATES * PLATE) as f64;
/// G-17: the highest y of the camera and of objects, in LDU.
pub const FLIGHT_MAX_Y: f64 = ((WORLD_HEIGHT_PLATES + FLIGHT_MARGIN_PLATES) * PLATE) as f64;

/// A place that has its own fly camera.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraPlace {
    /// The world.
    World,
    /// The studio.
    Studio,
}

/// The cameras of the game.
pub trait CameraRig {
    /// The pose that the renderer uses now.
    fn pose(&self) -> CameraPose;
    /// Sets the pose that the renderer uses now. It does not change a stored pose.
    fn set_pose(&mut self, pose: CameraPose);
    /// The fly camera of a place. The save file keeps these (G-28). After remote
    /// control, the rig shows the stored world pose again (REM-09).
    fn stored_pose(&self, place: CameraPlace) -> CameraPose;
    /// Sets the fly camera of a place, for example after a load or for the key H.
    fn set_stored_pose(&mut self, place: CameraPlace, pose: CameraPose);
    /// Each frame, before the renderer. `dt` is in seconds.
    fn update(&mut self, dt: f64, input: &InputState, state: &GameState, terrain: &dyn Terrain);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pose_looks_along_minus_z_and_turns_left_and_up() {
        let pose = |yaw, pitch| CameraPose { pos: DVec3::ZERO, yaw, pitch };
        let quarter = std::f64::consts::FRAC_PI_2;
        assert!(pose(0.0, 0.0).direction().distance(DVec3::NEG_Z) < 1e-12);
        assert!(pose(quarter, 0.0).direction().distance(DVec3::NEG_X) < 1e-12);
        assert!(pose(0.3, quarter).direction().distance(DVec3::Y) < 1e-12);
    }
}
