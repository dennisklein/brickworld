//! Enters and leaves the studio, discards the build and does the clicks of the panel.

use crate::spawn::spawn;
use brick_core::game::Game;
use brick_core::input::{Action, Hold};
use brick_core::state::{PickerId, Place};

/// A click in the panel.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// Opens or closes a picker.
    Pick(PickerId),
    /// OBJ-04: the remove switch.
    Remove(bool),
    /// G-04: turns the front arrow by 90 degrees.
    TurnFront,
    /// OBJ-09.
    Spawn,
    /// G-09: goes back to the world and keeps the build.
    Leave,
}

/// What the player did with the panel since the last frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Clicks {
    pub commands: Vec<Command>,
    /// G-09: the player holds the Discard button.
    pub discard: bool,
}

/// The rules of the studio.
#[derive(Default)]
pub struct Flow {
    discard: Hold,
    /// The mouse was free in the frame before, and no picker was open.
    was_free: bool,
}

/// True when the build can change (B-06).
pub fn can_change(game: &Game) -> bool {
    game.state.place == Place::Studio && !game.state.read_only
}

/// OBJ-09: puts the build into the world and goes there.
fn spawn_build(game: &mut Game) {
    if can_change(game) && game.world.frame_len(brick_core::world::Frame::Studio) > 0 {
        game.state.toggle_studio();
        spawn(game);
        // G-10: an empty studio starts with a brick.
        game.state.set_studio_remove(false);
    }
}

impl Flow {
    /// One frame.
    pub fn update(&mut self, game: &mut Game, clicks: Clicks, dt: f64) {
        // CAM-08, B-04: the first Esc frees the mouse or closes a picker. When it comes
        // here, this is done already. Only an Esc while the mouse is free leaves.
        let leaves = game.input.pressed(Action::Cancel) && self.was_free;
        if leaves && game.state.place == Place::Studio {
            game.state.toggle_studio();
        }
        // UI-08: keys work only while the game has the mouse.
        if game.state.accepts_game_input() {
            if game.input.pressed(Action::Studio) {
                game.state.toggle_studio();
            } else if game.input.pressed(Action::Confirm) {
                spawn_build(game);
            }
        }
        for command in clicks.commands {
            // A click can come after the studio closed.
            if game.state.place == Place::Studio {
                run(game, command);
            }
        }
        if self.discard.update(clicks.discard && can_change(game), dt) {
            game.world.discard_studio();
            game.state.set_studio_remove(false);
        }
        self.was_free = !game.state.pointer_locked && game.state.picker.is_none();
    }

    /// G-09: how long the player held the Discard button, 0 to 1.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn discard_progress(&self) -> f64 {
        self.discard.progress()
    }
}

fn run(game: &mut Game, command: Command) {
    match command {
        Command::Pick(picker) => game.state.toggle_picker(picker),
        Command::Remove(on) => game.state.set_studio_remove(on),
        Command::TurnFront if can_change(game) => {
            game.world.set_studio_front(game.world.studio_front() + 1);
        }
        Command::TurnFront => {}
        Command::Spawn => spawn_build(game),
        Command::Leave => game.state.toggle_studio(),
    }
    if game.state.place == Place::World {
        // The player clicked with a free mouse and continues to play in the world.
        game.input_source.capture_pointer();
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use brick_core::camera::CameraPose;
    use brick_core::colors::ColorId;
    use brick_core::glam::{DVec3, IVec3};
    use brick_core::null::FixedCamera;
    use brick_core::rot::Rot;
    use brick_core::state::ToolId;
    use brick_core::units::PLATE;
    use brick_core::world::{BrickInit, Frame};
    use brick_fixtures::{BoxSnap, FlatTerrain, fixture_pack};
    use std::rc::Rc;

    pub const GROUND: f64 = (FlatTerrain::GROUND * PLATE) as f64;
    /// The camera of the world: above the ground, along -Z.
    pub const CAMERA: CameraPose =
        CameraPose { pos: DVec3::new(0.0, GROUND + 800.0, 0.0), yaw: 0.0, pitch: 0.0 };

    /// A game in the world, and the player has the mouse in the game.
    pub fn game() -> Game {
        let mut game = Game::null(Rc::new(fixture_pack()));
        game.terrain = Box::new(FlatTerrain::new(1));
        game.snap = Box::new(BoxSnap);
        game.camera = Box::new(FixedCamera::new(CAMERA));
        game.state.pointer_locked = true;
        game
    }

    pub fn add(game: &mut Game, pos: IVec3, frame: Frame) {
        let part = game.pack.find("fixture:brick-2x4").unwrap();
        let init = BrickInit { part, color: ColorId::RED, pos, rot: Rot::IDENTITY, frame };
        game.world.add_brick(init).unwrap();
    }

    /// A game in the studio with one brick.
    fn studio() -> (Game, Flow) {
        let (mut game, mut flow) = (game(), Flow::default());
        tap(&mut game, &mut flow, Action::Studio);
        assert_eq!(game.state.place, Place::Studio);
        add(&mut game, IVec3::new(0, 24, 0), Frame::Studio);
        (game, flow)
    }

    fn step(game: &mut Game, flow: &mut Flow, clicks: Clicks) {
        flow.update(game, clicks, 0.1);
        game.input.end_frame();
    }

    fn tap(game: &mut Game, flow: &mut Flow, action: Action) {
        game.input.press(action);
        step(game, flow, Clicks::default());
        game.input.release(action);
        step(game, flow, Clicks::default());
    }

    fn click(game: &mut Game, flow: &mut Flow, command: Command) {
        step(game, flow, Clicks { commands: vec![command], discard: false });
    }

    fn build_len(game: &Game) -> usize {
        game.world.frame_len(Frame::Studio)
    }

    #[test]
    fn g_09_o_leaves_the_studio_and_the_build_stays() {
        let (mut game, mut flow) = studio();
        tap(&mut game, &mut flow, Action::Studio);
        assert_eq!((game.state.place, build_len(&game)), (Place::World, 1));
        tap(&mut game, &mut flow, Action::Studio);
        assert_eq!((game.state.place, build_len(&game)), (Place::Studio, 1));
    }

    #[test]
    fn ui_08_the_keys_do_nothing_with_an_open_picker_or_a_free_mouse() {
        let (mut game, mut flow) = studio();
        for (picker, locked) in [(Some(PickerId::Brick), true), (None, false)] {
            (game.state.picker, game.state.pointer_locked) = (picker, locked);
            tap(&mut game, &mut flow, Action::Studio);
            tap(&mut game, &mut flow, Action::Confirm);
            assert_eq!((game.state.place, build_len(&game)), (Place::Studio, 1));
        }
    }

    #[test]
    fn obj_08_and_cam_08_the_second_esc_leaves_and_the_build_stays() {
        let (mut game, mut flow) = studio();
        // The browser frees the mouse before the action comes.
        game.state.pointer_locked = false;
        tap(&mut game, &mut flow, Action::Cancel);
        assert_eq!(game.state.place, Place::Studio);
        tap(&mut game, &mut flow, Action::Cancel);
        assert_eq!((game.state.place, build_len(&game)), (Place::World, 1));
        tap(&mut game, &mut flow, Action::Cancel);
        assert_eq!(game.state.place, Place::World);
    }

    #[test]
    fn cam_08_the_esc_that_closes_a_picker_does_not_leave_the_studio() {
        let (mut game, mut flow) = studio();
        game.state.toggle_picker(PickerId::Brick);
        game.state.pointer_locked = false;
        step(&mut game, &mut flow, Clicks::default());
        // The tool host closes the picker before the features run.
        game.state.close_picker();
        tap(&mut game, &mut flow, Action::Cancel);
        assert_eq!(game.state.place, Place::Studio);
    }

    #[test]
    fn obj_09_enter_spawns_the_build_and_goes_to_the_world() {
        let (mut game, mut flow) = studio();
        game.state.set_studio_remove(true);
        tap(&mut game, &mut flow, Action::Confirm);
        assert_eq!((game.state.place, build_len(&game)), (Place::World, 0));
        assert_eq!(game.state.studio_tool, ToolId::Brick, "the next build starts with a brick");
        assert_eq!(game.world.objects().count(), 1);
        // Enter does nothing in the world and in an empty studio.
        tap(&mut game, &mut flow, Action::Confirm);
        tap(&mut game, &mut flow, Action::Studio);
        tap(&mut game, &mut flow, Action::Confirm);
        assert_eq!(game.state.place, Place::Studio);
        assert_eq!(game.world.objects().count(), 1);
    }

    #[test]
    fn obj_10_a_spawned_object_does_not_come_back_into_the_studio() {
        let (mut game, mut flow) = studio();
        tap(&mut game, &mut flow, Action::Confirm);
        tap(&mut game, &mut flow, Action::Studio);
        assert_eq!(build_len(&game), 0);
    }

    #[test]
    fn obj_04_the_panel_does_the_same_as_the_keys_with_a_free_mouse() {
        let (mut game, mut flow) = studio();
        game.state.pointer_locked = false;
        click(&mut game, &mut flow, Command::Remove(true));
        assert_eq!(game.state.active_tool(), Some(ToolId::Delete));
        click(&mut game, &mut flow, Command::Pick(PickerId::Color));
        assert_eq!(game.state.picker, Some(PickerId::Color));
        click(&mut game, &mut flow, Command::Pick(PickerId::Color));
        click(&mut game, &mut flow, Command::Leave);
        assert_eq!((game.state.place, build_len(&game)), (Place::World, 1));
        // A click that comes late does nothing.
        click(&mut game, &mut flow, Command::Spawn);
        assert_eq!(build_len(&game), 1);
        game.state.toggle_studio();
        click(&mut game, &mut flow, Command::Spawn);
        assert_eq!((game.state.place, build_len(&game)), (Place::World, 0));
    }

    #[test]
    fn g_04_the_button_turns_the_front_arrow_by_90_degrees() {
        let (mut game, mut flow) = studio();
        for front in [1, 2, 3, 0] {
            click(&mut game, &mut flow, Command::TurnFront);
            assert_eq!(game.world.studio_front(), front);
        }
    }

    #[test]
    fn g_09_discard_needs_one_second_and_the_studio_stays_open() {
        let (mut game, mut flow) = studio();
        game.state.set_studio_remove(true);
        let hold = Clicks { commands: Vec::new(), discard: true };
        for _ in 0..8 {
            step(&mut game, &mut flow, hold.clone());
        }
        assert_eq!(build_len(&game), 1);
        assert!(flow.discard_progress() > 0.7);
        for _ in 0..3 {
            step(&mut game, &mut flow, hold.clone());
        }
        assert_eq!((game.state.place, build_len(&game)), (Place::Studio, 0));
        // An empty studio starts with a brick, not with the remove switch (G-10).
        assert_eq!(game.state.active_tool(), Some(ToolId::Brick));
    }

    #[test]
    fn b_06_a_tab_that_cannot_build_does_not_change_the_build() {
        let (mut game, mut flow) = studio();
        game.state.read_only = true;
        tap(&mut game, &mut flow, Action::Confirm);
        click(&mut game, &mut flow, Command::TurnFront);
        for _ in 0..20 {
            step(&mut game, &mut flow, Clicks { commands: Vec::new(), discard: true });
        }
        assert_eq!((game.state.place, build_len(&game)), (Place::Studio, 1));
        assert_eq!(game.world.studio_front(), 0);
    }
}
