//! Camera. Moves the camera: free flight in the world and in the studio (CAM, OBJ-03).
//!
//! The rig keeps one fly camera for each place. The rules of the flight are in
//! [`brick_core::flight`], because a controlled object uses them too. The camera goes
//! through all things (CAM-02), so it never reads the blocks of the terrain.
//!
//! The rig handles the key H (G-28): in the world it goes to the start point of the
//! world, and in the studio to the start view of the studio.

use brick_core::camera::{CameraPlace, CameraPose, CameraRig};
use brick_core::flight::{Flight, PITCH_LIMIT, turn, wish};
use brick_core::glam::DVec3;
use brick_core::input::{Action, InputState};
use brick_core::state::{GameState, Place, ToolId};
use brick_core::terrain::Terrain;
use brick_core::units::STUD;

/// Makes the camera at this pose. The studio camera has its own start (OBJ-03).
pub fn create_camera(start: CameraPose) -> Box<dyn CameraRig> {
    Box::new(FlyRig {
        pose: start,
        stored: [start, studio_start()],
        place: Some(CameraPlace::World),
        flight: Flight::default(),
    })
}

/// OBJ-03: the studio camera starts at an angle and looks down at the center of the
/// floor, which has the height 0.
fn studio_start() -> CameraPose {
    let pos = DVec3::new(8.0, 10.0, 12.0) * f64::from(STUD);
    let level = pos.x.hypot(pos.z);
    CameraPose { pos, yaw: pos.x.atan2(pos.z), pitch: -pos.y.atan2(level) }
}

struct FlyRig {
    /// What the renderer uses.
    pose: CameraPose,
    /// The fly cameras, by `CameraPlace`.
    stored: [CameraPose; 2],
    /// The fly camera that moved last. `None` during remote control.
    place: Option<CameraPlace>,
    flight: Flight,
}

/// B-03: during a terrain drag, Shift sets the box and does not fly down.
fn shift_flies(input: &InputState, state: &GameState) -> bool {
    let button = input.held(Action::Primary) || input.held(Action::Secondary);
    !(button && state.active_tool() == Some(ToolId::Terrain))
}

impl CameraRig for FlyRig {
    fn pose(&self) -> CameraPose {
        self.pose
    }

    fn set_pose(&mut self, pose: CameraPose) {
        self.pose = pose;
    }

    fn stored_pose(&self, place: CameraPlace) -> CameraPose {
        self.stored[place as usize]
    }

    fn set_stored_pose(&mut self, place: CameraPlace, pose: CameraPose) {
        // The pose can come from a file, so its values can be wrong.
        if pose.pos.is_finite() && pose.yaw.is_finite() && pose.pitch.is_finite() {
            let pitch = pose.pitch.clamp(-PITCH_LIMIT, PITCH_LIMIT);
            self.stored[place as usize] = CameraPose { pitch, ..pose };
            if self.place == Some(place) {
                self.flight.stop();
            }
        }
    }

    fn update(&mut self, dt: f64, input: &InputState, state: &GameState, terrain: &dyn Terrain) {
        let place = match state.place {
            Place::World => Some(CameraPlace::World),
            Place::Studio => Some(CameraPlace::Studio),
            Place::Remote(_) => None,
        };
        if place != self.place {
            self.place = place;
            self.flight.stop();
        }
        let Some(place) = place else { return };
        let mut pose = self.stored[place as usize];
        let mut speed = DVec3::ZERO;
        if state.accepts_game_input() {
            if input.pressed(Action::Home) {
                self.flight.stop();
                pose = match place {
                    CameraPlace::World => {
                        CameraPose { pos: terrain.start_point(), yaw: 0.0, pitch: 0.0 }
                    }
                    CameraPlace::Studio => studio_start(),
                };
            }
            (pose.yaw, pose.pitch) =
                turn(pose.yaw, pose.pitch, input.look, state.settings.mouse_sensitivity);
            speed = wish(input, &pose, shift_flies(input, state));
        }
        pose.pos = self.flight.step(pose.pos, speed, dt);
        self.stored[place as usize] = pose;
        self.pose = pose;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use brick_core::null::NullTerrain;
    use brick_core::state::PickerId;
    use brick_core::world::ObjectId;

    const START: CameraPose =
        CameraPose { pos: DVec3::new(0.0, 1000.0, 0.0), yaw: 0.0, pitch: 0.0 };

    fn playing() -> GameState {
        GameState { pointer_locked: true, ..GameState::default() }
    }

    fn held(actions: &[Action]) -> InputState {
        let mut input = InputState::default();
        actions.iter().for_each(|action| input.press(*action));
        input
    }

    fn second(rig: &mut dyn CameraRig, input: &InputState, state: &GameState) {
        for _ in 0..60 {
            rig.update(1.0 / 60.0, input, state, &NullTerrain::default());
        }
    }

    #[test]
    fn cam_01_flies_forward_about_20_studs_in_a_second() {
        let mut rig = create_camera(START);
        second(&mut *rig, &held(&[Action::MoveForward]), &playing());
        let way = START.pos.z - rig.pose().pos.z;
        assert!((way - 400.0).abs() < 2.0 * 20.0, "{way}");
        assert_eq!(rig.pose(), rig.stored_pose(CameraPlace::World));
    }

    #[test]
    fn ui_08_does_not_move_with_an_open_picker_or_a_free_mouse() {
        let mut input = held(&[Action::MoveForward, Action::Home]);
        input.look = (50.0, 50.0);
        let picker = GameState { picker: Some(PickerId::Color), ..playing() };
        for state in [picker, GameState::default()] {
            let mut rig = create_camera(START);
            second(&mut *rig, &input, &state);
            assert_eq!(rig.pose(), START);
        }
    }

    #[test]
    fn b_03_shift_flies_down_but_not_in_a_terrain_drag() {
        let after = |tool, actions: &[Action]| {
            let mut rig = create_camera(START);
            second(&mut *rig, &held(actions), &GameState { tool, ..playing() });
            rig.pose().pos.y
        };
        use Action::{MoveDown, Primary, Secondary};
        assert!(after(ToolId::Terrain, &[MoveDown]) < 700.0);
        assert_eq!(after(ToolId::Terrain, &[Primary, MoveDown]), 1000.0);
        assert_eq!(after(ToolId::Terrain, &[Secondary, MoveDown]), 1000.0);
        assert!(after(ToolId::Paint, &[Primary, MoveDown]) < 700.0);
    }

    #[test]
    fn obj_03_the_studio_has_its_own_camera_that_looks_down_at_the_floor() {
        let mut rig = create_camera(START);
        let mut state = playing();
        state.toggle_studio();
        second(&mut *rig, &InputState::default(), &state);
        let ray = rig.pose().aim_ray();
        assert!(ray.at(ray.origin.length()).length() < 1e-6, "it looks at the floor center");
        assert!(ray.origin.y > 0.0 && ray.dir.y < 0.0);
        second(&mut *rig, &held(&[Action::MoveUp]), &state);
        state.toggle_studio();
        second(&mut *rig, &InputState::default(), &state);
        assert_eq!(rig.pose(), START);
        assert_ne!(rig.stored_pose(CameraPlace::Studio), studio_start());
    }

    #[test]
    fn rem_09_shows_the_world_camera_again_after_remote_control() {
        let mut rig = create_camera(START);
        let mut state = playing();
        assert!(state.enter_remote(ObjectId(1)));
        let chase = CameraPose { pos: DVec3::splat(9.0), yaw: 1.0, pitch: 0.1 };
        rig.set_pose(chase);
        second(&mut *rig, &held(&[Action::MoveForward]), &state);
        assert_eq!((rig.pose(), rig.stored_pose(CameraPlace::World)), (chase, START));
        state.leave_remote();
        second(&mut *rig, &InputState::default(), &state);
        assert_eq!(rig.pose(), START);
    }

    #[test]
    fn g_28_h_goes_to_the_start_point_of_the_world() {
        let mut rig = create_camera(CameraPose { yaw: 1.0, ..START });
        second(&mut *rig, &held(&[Action::Home]), &playing());
        let start = NullTerrain::default().start_point();
        assert_eq!(rig.pose(), CameraPose { pos: start, yaw: 0.0, pitch: 0.0 });
    }

    #[test]
    fn g_28_a_stored_pose_shows_in_the_next_frame_and_wrong_values_do_nothing() {
        let mut rig = create_camera(START);
        let pose = CameraPose { pos: DVec3::new(1.0, 2.0, 3.0), yaw: 0.5, pitch: -9.0 };
        rig.set_stored_pose(CameraPlace::World, pose);
        rig.set_stored_pose(CameraPlace::World, CameraPose { yaw: f64::NAN, ..START });
        second(&mut *rig, &InputState::default(), &playing());
        assert_eq!(rig.pose(), CameraPose { pitch: -PITCH_LIMIT, ..pose });
    }
}
