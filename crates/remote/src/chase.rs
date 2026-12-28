//! REM-03: the camera behind a controlled object.

use brick_core::camera::CameraPose;
use brick_core::glam::DVec3;

/// How far the camera is above the tail of the object, as an angle around the object.
const ABOVE: f64 = 16.0 * std::f64::consts::PI / 180.0;
/// How far the camera looks down compared with the nose. It is less than [`ABOVE`], so
/// the object is a little below the screen center and the player sees where it flies.
const LOOK_DOWN: f64 = 10.0 * std::f64::consts::PI / 180.0;
/// The object is not in the screen center, so it needs more space.
const MORE_SPACE: f64 = 1.15;

/// The camera pose behind an object that flies along `yaw` and `pitch`.
/// `view_distance` is from `brick_core::body::Body::view_distance`.
pub fn chase_pose(center: DVec3, yaw: f64, pitch: f64, view_distance: f64) -> CameraPose {
    let from_tail = CameraPose { pos: center, yaw, pitch: pitch - ABOVE }.direction();
    // The pitch can go past straight down. The camera must do this too: a limit would
    // move the object on the screen.
    let pos = center - from_tail * view_distance * MORE_SPACE;
    CameraPose { pos, yaw, pitch: pitch - LOOK_DOWN }
}

#[cfg(test)]
mod tests {
    use super::*;
    use brick_core::flight::PITCH_LIMIT;
    use brick_core::units::FIELD_OF_VIEW_DEGREES;

    #[test]
    fn rem_03_the_camera_is_behind_and_slightly_above_and_sees_all_of_the_object() {
        let center = DVec3::new(100.0, 900.0, -50.0);
        let level = chase_pose(center, 0.0, 0.0, 200.0);
        assert!(level.pos.z > center.z + 200.0, "behind: the nose points along -Z");
        let above = level.pos.y - center.y;
        assert!(above > 0.0 && above < 100.0, "{above}");

        // `Body::view_distance` is at least this much for a body with the radius 1.
        let view = 1.0 / f64::from(FIELD_OF_VIEW_DEGREES / 2.0).to_radians().sin() * 1.1;
        for pitch in [-PITCH_LIMIT, -0.8, 0.0, 0.8, PITCH_LIMIT] {
            let pose = chase_pose(center, 2.0, pitch, view);
            let to_object = center - pose.pos;
            let off = pose.direction().angle_between(to_object).to_degrees();
            let radius = (1.0 / to_object.length()).asin().to_degrees();
            assert!((off - 6.0).abs() < 1e-6, "the same place on the screen: {off}");
            assert!(off + radius < f64::from(FIELD_OF_VIEW_DEGREES / 2.0), "{off} {radius}");
        }
    }
}
