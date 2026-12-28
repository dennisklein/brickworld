//! Takes, flies, parks, removes and releases an object.

use crate::chase::chase_pose;
use brick_core::body::{Body, nearest_quarter};
use brick_core::camera::CameraPose;
use brick_core::flight::{Flight, turn, wish};
use brick_core::game::Game;
use brick_core::glam::{DQuat, DVec3};
use brick_core::input::{Action, Hold};
use brick_core::snap::{AimHit, SnapContext};
use brick_core::state::Place;
use brick_core::world::{Frame, GameObject, ObjectId};
use std::f64::consts::FRAC_PI_2;

/// The text below the crosshair when the key finds no object.
const NO_OBJECT: &str = "Point at an object";
const NOTICE_SECONDS: f64 = 1.5;

/// The remote control. It has a session while the player controls an object.
#[derive(Default)]
pub struct Control {
    session: Option<Session>,
    /// How long [`NO_OBJECT`] still shows.
    notice: f64,
}

struct Session {
    id: ObjectId,
    /// The bricks cannot change during remote control, so this stays correct.
    body: Body,
    /// See [`GameObject::front`].
    front: u8,
    /// The center of the object in the world. The object turns around it (G-04).
    center: DVec3,
    /// The direction of the nose. There is no roll (REM-05).
    yaw: f64,
    pitch: f64,
    flight: Flight,
    remove: Hold,
}

/// The direction of an object whose nose points along `yaw` and `pitch`.
fn object_quat(yaw: f64, pitch: f64, front: u8) -> DQuat {
    DQuat::from_rotation_y(yaw)
        * DQuat::from_rotation_x(pitch)
        * DQuat::from_rotation_y(-f64::from(front) * FRAC_PI_2)
}

impl Session {
    fn new(game: &Game, id: ObjectId) -> Option<Self> {
        let object: &GameObject = game.world.object(id)?;
        let body = Body::of_frame(&game.world, &game.pack, Frame::Object(id))?;
        let nose = object.nose();
        Some(Self {
            id,
            front: object.front,
            center: object.to_world(body.center()),
            yaw: (-nose.x).atan2(-nose.z),
            pitch: nose.y.clamp(-1.0, 1.0).asin(),
            body,
            flight: Flight::default(),
            remove: Hold::default(),
        })
    }

    /// REM-05, REM-06, REM-07: one frame of flight.
    fn fly(&mut self, game: &mut Game, dt: f64) {
        let before = (self.center, self.yaw, self.pitch);
        let mut speed = DVec3::ZERO;
        if game.state.can_build() {
            let look = game.input.look;
            if look != (0.0, 0.0) {
                let sensitivity = game.state.settings.mouse_sensitivity;
                (self.yaw, self.pitch) = turn(self.yaw, self.pitch, look, sensitivity);
            }
            let nose = CameraPose { pos: self.center, yaw: self.yaw, pitch: self.pitch };
            speed = wish(&game.input, &nose, true);
        }
        self.center = self.flight.step(self.center, speed, dt);
        // An object that stands still makes no change, so the game does not save it
        // again and again.
        if before != (self.center, self.yaw, self.pitch) {
            let quat = object_quat(self.yaw, self.pitch, self.front);
            let pos = self.center - quat * self.body.center();
            let _ = game.world.move_object(self.id, pos, quat);
        }
    }

    /// G-27: level, turned to the nearest 90 degrees, on the stud grid, and higher if
    /// something is in the way.
    fn park(&mut self, game: &mut Game) {
        let heading = nearest_quarter(self.yaw);
        let start =
            self.body.level_pose(self.body.center(), self.center, (heading + 4 - self.front) % 4);
        let ctx = SnapContext { world: &game.world, pack: &game.pack, terrain: &*game.terrain };
        let own = Some(self.id);
        let pose = self.body.raise_until_free(&ctx, &mut *game.snap, start, own, |_, _| true);
        let _ = game.world.move_object(self.id, pose.position(), pose.quat());
        self.center = pose.to_world(self.body.center());
        (self.yaw, self.pitch) = (f64::from(heading) * FRAC_PI_2, 0.0);
        self.flight.stop();
    }
}

impl Control {
    /// One frame.
    pub fn update(&mut self, game: &mut Game, dt: f64) {
        self.notice -= dt;
        let (key, playing) = (game.input.pressed(Action::Remote), game.state.accepts_game_input());
        match game.state.remote_object() {
            // B-04: with Esc, the browser frees the mouse and the object is released.
            Some(_) if (key && playing) || game.input.pressed(Action::Cancel) => {
                game.state.leave_remote();
            }
            // B-06: a different tab has the world.
            Some(_) if game.state.read_only => game.state.leave_remote(),
            None if key && game.state.can_build() => self.take(game),
            _ => {}
        }
        // An opened world changes the place, and its objects have other ids.
        let id = game.state.remote_object();
        if self.session.as_ref().map(|session| session.id) != id {
            self.session = id.and_then(|id| Session::new(game, id));
        }
        match &mut self.session {
            Some(session) => {
                if session.remove.update(game.input.held(Action::RemoveObject), dt) {
                    // G-26. The camera rig shows the camera of the world again.
                    let _ = game.world.remove_object(session.id);
                    game.state.leave_remote();
                    self.session = None;
                    return;
                }
                if game.input.pressed(Action::Park) && playing {
                    session.park(game);
                }
                session.fly(game, dt);
                let distance = session.body.view_distance(session.body.center());
                let camera = chase_pose(session.center, session.yaw, session.pitch, distance);
                game.camera.set_pose(camera);
            }
            // The object does not exist.
            None => game.state.leave_remote(),
        }
        if self.notice > 0.0 && self.session.is_none() {
            game.tool_status.label.get_or_insert_with(|| NO_OBJECT.to_string());
        }
    }

    /// REM-01: takes the object at the crosshair.
    fn take(&mut self, game: &mut Game) {
        let object = match game.aim() {
            Some(AimHit::Brick(hit)) => match hit.brick.frame {
                Frame::Object(id) => Some(id),
                Frame::World | Frame::Studio => None,
            },
            _ => None,
        };
        self.notice = 0.0;
        if let Some(id) = object {
            game.state.enter_remote(id);
        } else if game.state.place == Place::World {
            self.notice = NOTICE_SECONDS;
        }
    }

    /// G-26: how long the player held the key to remove the object, 0 to 1.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn remove_progress(&self) -> f64 {
        self.session.as_ref().map_or(0.0, |session| session.remove.progress())
    }
}

#[cfg(test)]
mod tests;
