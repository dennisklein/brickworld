//! Flight that the camera and a controlled object share (CAM-01, CAM-03, REM-05, REM-06,
//! G-04, G-17, G-23). The numbers of the two are the same, so the rules are here.
//!
//! Each frame, a user of this module calls [`turn`] with the mouse movement, makes a
//! wish with [`wish`] and moves with [`Flight::step`]. It must do this only while
//! [`GameState::accepts_game_input`](crate::state::GameState::accepts_game_input) is
//! true. When it is false, a step with the wish `DVec3::ZERO` gives the soft stop.

use crate::camera::{CameraPose, FLIGHT_MAX_Y, FLIGHT_MIN_Y};
use crate::input::{Action, InputState};
use crate::units::{FLY_FAST_SPEED_STUDS, FLY_SPEED_STUDS, STUD};
use glam::DVec3;

/// CAM-03 and G-04: the pitch never goes above this or below its negative, in radians.
/// It is 89.5 degrees, a little before straight up, so the view always has a side.
pub const PITCH_LIMIT: f64 = 89.5 * std::f64::consts::PI / 180.0;
/// Radians for one CSS pixel of mouse movement at the sensitivity 1.
pub const LOOK_RADIANS_PER_PIXEL: f64 = 0.0022;

/// G-23: time constant of the soft start and stop, in seconds.
const SOFT_SECONDS: f64 = 0.08;
/// G-17: near a limit, the speed is not more than the distance divided by this time.
const LIMIT_SECONDS: f64 = 0.25;
/// Below this speed in LDU per second, a flight that stops stands still.
const STILL_SPEED: f64 = 0.5;

/// Turns a yaw and pitch by a mouse movement ([`InputState::look`]).
/// `sensitivity` is the setting `mouse_sensitivity`.
pub fn turn(yaw: f64, pitch: f64, look: (f64, f64), sensitivity: f32) -> (f64, f64) {
    let scale = LOOK_RADIANS_PER_PIXEL * f64::from(sensitivity);
    let yaw = (yaw - look.0 * scale + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU)
        - std::f64::consts::PI;
    (yaw, (pitch - look.1 * scale).clamp(-PITCH_LIMIT, PITCH_LIMIT))
}

/// The speed that the held keys ask for, in LDU per second. W and S fly along the view
/// of `pose`, A and D to its sides, and Space and Shift up and down in the world.
/// `down` is false when Shift has a different effect, as in a terrain drag (B-03).
pub fn wish(input: &InputState, pose: &CameraPose, down: bool) -> DVec3 {
    let axis = |plus, minus| f64::from(input.held(plus)) - f64::from(input.held(minus));
    let right = DVec3::new(pose.yaw.cos(), 0.0, -pose.yaw.sin());
    let mut up = f64::from(input.held(Action::MoveUp));
    if down {
        up -= f64::from(input.held(Action::MoveDown));
    }
    let direction = pose.direction() * axis(Action::MoveForward, Action::MoveBack)
        + right * axis(Action::MoveRight, Action::MoveLeft)
        + DVec3::Y * up;
    let speed = if input.fast { FLY_FAST_SPEED_STUDS } else { FLY_SPEED_STUDS };
    direction.normalize_or_zero() * speed * f64::from(STUD)
}

/// The speed of something that flies, with a soft start and stop.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Flight {
    velocity: DVec3,
}

impl Flight {
    /// The speed now, in LDU per second.
    pub fn velocity(&self) -> DVec3 {
        self.velocity
    }

    /// Stands still immediately.
    pub fn stop(&mut self) {
        self.velocity = DVec3::ZERO;
    }

    /// Moves `pos` for `dt` seconds and returns the new position. The result does not
    /// depend on the frame rate. G-17: the flight stops softly at the limits of y.
    pub fn step(&mut self, pos: DVec3, mut wish: DVec3, dt: f64) -> DVec3 {
        wish.y = wish.y.clamp(
            ((FLIGHT_MIN_Y - pos.y) / LIMIT_SECONDS).min(0.0),
            ((FLIGHT_MAX_Y - pos.y) / LIMIT_SECONDS).max(0.0),
        );
        // The exact solution of: the speed goes to the wish in SOFT_SECONDS.
        let rest = (-dt / SOFT_SECONDS).exp();
        let gap = self.velocity - wish;
        let mut next = pos + wish * dt + gap * SOFT_SECONDS * (1.0 - rest);
        self.velocity = wish + gap * rest;
        if wish == DVec3::ZERO && self.velocity.length() < STILL_SPEED {
            self.stop();
        }
        next.y = next.y.clamp(FLIGHT_MIN_Y, FLIGHT_MAX_Y);
        next
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: f64 = 1.0 / 60.0;
    const LEVEL: CameraPose = CameraPose { pos: DVec3::ZERO, yaw: 0.0, pitch: 0.0 };

    fn held(actions: &[Action]) -> InputState {
        let mut input = InputState::default();
        actions.iter().for_each(|action| input.press(*action));
        input
    }

    fn fly(mut pos: DVec3, wish: DVec3, seconds: f64, dt: f64) -> (DVec3, Flight) {
        let mut flight = Flight::default();
        for _ in 0..(seconds / dt).round() as u32 {
            pos = flight.step(pos, wish, dt);
        }
        (pos, flight)
    }

    #[test]
    fn cam_01_wasd_follow_the_view_and_space_and_shift_the_world() {
        let looks_up = CameraPose { pitch: 0.5, ..LEVEL };
        let speed = FLY_SPEED_STUDS * f64::from(STUD);
        let near = |a: DVec3, b: DVec3| assert!(a.distance(b) < 1e-9, "{a} is not {b}");
        near(wish(&held(&[Action::MoveForward]), &looks_up, true), looks_up.direction() * speed);
        near(wish(&held(&[Action::MoveRight]), &looks_up, true), DVec3::X * speed);
        near(wish(&held(&[Action::MoveUp]), &looks_up, true), DVec3::Y * speed);
        near(wish(&held(&[Action::MoveDown]), &looks_up, true), DVec3::NEG_Y * speed);
        near(wish(&held(&[Action::MoveDown]), &looks_up, false), DVec3::ZERO);
        near(wish(&held(&[Action::MoveForward, Action::MoveBack]), &LEVEL, true), DVec3::ZERO);
        // Two keys are not faster than one.
        let diagonal = wish(&held(&[Action::MoveForward, Action::MoveLeft]), &LEVEL, true);
        assert!((diagonal.length() - speed).abs() < 1e-9);
    }

    #[test]
    fn cam_03_the_view_turns_with_the_mouse_and_never_flips() {
        let (yaw, pitch) = turn(0.0, 0.0, (100.0, -50.0), 1.0);
        assert!(yaw < 0.0 && pitch > 0.0, "right and up");
        assert_eq!(turn(0.0, 0.0, (0.0, -1e6), 1.0).1, PITCH_LIMIT);
        assert_eq!(turn(0.0, 0.0, (0.0, 1e6), 1.0).1, -PITCH_LIMIT);
        assert!((turn(0.0, 0.0, (100.0, 0.0), 2.0).0 - 2.0 * yaw).abs() < 1e-12);
        // The yaw stays small after many turns.
        assert!(turn(3.1, 0.0, (-1e6, 0.0), 1.0).0.abs() <= std::f64::consts::PI);
    }

    #[test]
    fn g_23_flies_20_or_80_studs_per_second_with_a_soft_start_and_stop() {
        let mut input = held(&[Action::MoveForward]);
        let slow = wish(&input, &LEVEL, true);
        input.fast = true;
        assert_eq!(wish(&input, &LEVEL, true), slow * 4.0);

        let (_, mut flight) = fly(DVec3::ZERO, slow, FRAME, FRAME);
        assert!(flight.velocity().length() < 100.0, "the first frame is slow");
        let (mut pos, moving) = fly(DVec3::ZERO, slow, 1.0, FRAME);
        assert!((moving.velocity().length() - 400.0).abs() < 1.0);
        flight = moving;
        let released = pos;
        for _ in 0..60 {
            pos = flight.step(pos, DVec3::ZERO, FRAME);
        }
        assert_eq!(flight, Flight::default(), "it stands still after a second");
        let slide = pos.distance(released);
        assert!(slide > 1.0 && slide < 2.0 * f64::from(STUD), "{slide}");
    }

    #[test]
    fn g_23_the_way_does_not_depend_on_the_frame_rate() {
        let speed = DVec3::new(0.0, 0.0, -400.0);
        let start = DVec3::new(0.0, 1000.0, 0.0);
        let (fast, _) = fly(start, speed, 1.0, 1.0 / 240.0);
        let (slow, _) = fly(start, speed, 1.0, 0.1);
        assert!(fast.distance(slow) < 1e-6);
    }

    #[test]
    fn g_17_stops_softly_100_plates_above_and_below_the_world() {
        for dt in [FRAME, 0.1] {
            let near_top = DVec3::Y * (FLIGHT_MAX_Y - 400.0);
            let (top, flight) = fly(near_top, DVec3::Y * 1600.0, 4.0, dt);
            assert!(FLIGHT_MAX_Y - top.y < 1.0 && top.y <= FLIGHT_MAX_Y);
            assert!(flight.velocity().y < 5.0, "it is slow at the limit");
            let near_bottom = DVec3::Y * (FLIGHT_MIN_Y + 400.0);
            let (bottom, _) = fly(near_bottom, DVec3::Y * -1600.0, 4.0, dt);
            assert!(bottom.y - FLIGHT_MIN_Y < 1.0 && bottom.y >= FLIGHT_MIN_Y);
        }
        let outside = DVec3::Y * (FLIGHT_MAX_Y + 500.0);
        assert_eq!(Flight::default().step(outside, DVec3::ZERO, FRAME).y, FLIGHT_MAX_Y);
    }
}
