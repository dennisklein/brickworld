//! The texts of the studio panel (OBJ-04, C-11).

use brick_core::game::Game;
use brick_core::input::Action;
use brick_core::snap::SnapMode;
use brick_core::state::ToolId;
use brick_core::world::Frame;

/// The names of the lines about the held brick, in the order of [`Data::held`].
pub const HELD: [&str; 5] = ["Number", "Size", "Direction", "Placement", "Snap"];

/// The live data of the panel.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Data {
    /// The number of bricks in the build.
    pub bricks: usize,
    /// The name of the selected color.
    pub color: &'static str,
    /// The remove switch.
    pub remove: bool,
    /// The name of the held brick, and its lines. `None` while the player removes.
    pub held: Option<(String, [String; 5])>,
}

/// Reads the data from the game.
pub fn data(game: &Game) -> Data {
    let state = &game.state;
    let remove = state.studio_tool == ToolId::Delete;
    let part = state.part.filter(|_| !remove).and_then(|part| game.pack.get(part));
    let held = part.map(|def| {
        let (size, angles) = (def.size, state.rot.angles());
        let plates = if size.height == 1.0 { "plate" } else { "plates" };
        let placement = match &game.tool_status.label {
            _ if !state.accepts_game_input() => "–",
            Some(label) => label,
            None if game.tool_status.out_of_reach => "Too far away",
            None => "Free",
        };
        let snap = match state.snap {
            SnapMode::Auto => "Automatic".into(),
            SnapMode::Manual { distance_studs } => format!("{distance_studs} studs away"),
        };
        let lines = [
            def.id.clone(),
            format!("{} × {} studs, {} {plates}", size.width, size.depth, size.height),
            format!("yaw {}°, pitch {}°, roll {}°", angles.yaw, angles.pitch, angles.roll),
            placement.to_string(),
            snap,
        ];
        (def.name.clone(), lines)
    });
    let bricks = game.world.frame_len(Frame::Studio);
    Data { bricks, color: state.color.info().name, remove, held }
}

/// The shortcuts of the studio: the effect, and the actions whose keys show. The keys of
/// the buttons are on the buttons.
pub fn help(remove: bool) -> Vec<(&'static str, Vec<Action>)> {
    use Action::*;
    let mut lines = if remove {
        vec![("Delete a brick", vec![Primary]), ("Back to placing", vec![ToolDelete])]
    } else {
        vec![
            ("Place the brick", vec![Primary]),
            ("Delete a brick", vec![Secondary]),
            ("Turn", vec![RotateLeft, RotateRight]),
            ("Tilt", vec![TiltForward, TiltBack]),
            ("Set the distance", vec![SnapNearer, SnapFarther]),
            ("Automatic distance", vec![SnapAuto]),
        ]
    };
    lines.push(("Fly", vec![MoveForward, MoveLeft, MoveBack, MoveRight]));
    lines.push(("Fly up, down", vec![MoveUp, MoveDown]));
    lines.push(("Free the mouse for the buttons", vec![Cancel]));
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flow::tests::{add, game};
    use brick_core::glam::IVec3;
    use brick_core::rot::Axis;
    use brick_core::state::Place;

    #[test]
    fn c_11_the_panel_shows_the_held_brick_its_rotation_and_the_snap_distance() {
        let mut game = game();
        game.state.place = Place::Studio;
        game.state.part = game.pack.find("fixture:plate-1x2");
        game.state.turn_held(Axis::PY, 1);
        game.state.step_snap(0.5, 3.0);
        add(&mut game, IVec3::ZERO, Frame::Studio);
        add(&mut game, IVec3::Y * 24, Frame::World);
        let shown = data(&game);
        assert_eq!(shown.bricks, 1, "only the build counts");
        let (name, lines) = shown.held.unwrap();
        assert_eq!(name, "Fixture Plate 1 x 2");
        let expected = [
            "fixture:plate-1x2",
            "2 × 1 studs, 1 plate",
            "yaw 90°, pitch 0°, roll 0°",
            "Free",
            "3.5 studs away",
        ];
        assert_eq!(lines, expected);
        game.tool_status.label = Some("No connection".into());
        assert_eq!(data(&game).held.unwrap().1[3], "No connection");
        game.state.set_studio_remove(true);
        assert_eq!(data(&game).held, None);
    }

    #[test]
    fn obj_07_the_help_has_the_brick_controls_and_no_paint() {
        let actions = |remove| help(remove).into_iter().flat_map(|line| line.1);
        for action in [Action::Primary, Action::RotateLeft, Action::TiltBack, Action::SnapAuto] {
            assert!(actions(false).any(|a| a == action), "{action:?}");
        }
        for remove in [false, true] {
            assert!(actions(remove).all(|a| a != Action::ToolPaint));
        }
    }
}
