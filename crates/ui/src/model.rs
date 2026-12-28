//! The texts of the panel, of the help and of the crosshair.

use brick_core::camera::CameraPose;
use brick_core::input::Action;
use brick_core::pack::BrickDef;
use brick_core::save::SaveStatus;
use brick_core::snap::SnapMode;
use brick_core::state::{GameState, Place, ToolId};
use brick_core::tools::ToolStatus;
use brick_core::units::{CHUNK_STUDS, PLATE, STUD};
use brick_core::world::{Frame, World};

/// UI-02: the name of the active tool. Tile mode shows only with the Terrain tool,
/// because it does nothing in the others.
pub fn tool_name(state: &GameState) -> &'static str {
    match state.active_tool() {
        Some(ToolId::Terrain) if state.tile_mode => "Terrain, smooth tiles",
        Some(ToolId::Terrain) => "Terrain, studs",
        Some(ToolId::Brick) => "Brick",
        Some(ToolId::Paint) => "Paint",
        Some(ToolId::Delete) => "Delete",
        None => "Object control",
    }
}

/// UI-02: the position in studs, and the height in plates.
pub fn position(pose: &CameraPose) -> String {
    let count = |value: f64, unit: i32| (value / f64::from(unit)).floor() as i64;
    format!(
        "{} / {}, height {}",
        count(pose.pos.x, STUD),
        count(pose.pos.z, STUD),
        count(pose.pos.y, PLATE)
    )
}

/// G-16: the unit of the render distance is a chunk of 32 studs.
pub fn render_distance(chunks: u32) -> String {
    format!("{chunks} chunks, {} studs", chunks * CHUNK_STUDS as u32)
}

/// SNP-09, SNP-10: automatic, or the manual distance.
pub fn snap(mode: SnapMode) -> String {
    match mode {
        SnapMode::Auto => "Automatic".into(),
        SnapMode::Manual { distance_studs } => format!("{distance_studs} studs away"),
    }
}

/// B-06, G-07.
pub fn save_status(status: SaveStatus) -> &'static str {
    match status {
        SaveStatus::Idle => "Saved",
        SaveStatus::Pending => "Saves soon",
        SaveStatus::ReadOnly => "Off, a different tab has the world",
        SaveStatus::Error => "Not saved",
    }
}

/// UI-07: the bricks of the player in the world, and the scenery bricks. The build in
/// the studio does not count: the studio panel has its own number (OBJ-04).
pub fn brick_counts(world: &World) -> String {
    let own = world.player_brick_count() - world.frame_len(Frame::Studio);
    format!("{own}, scenery {}", world.scenery_brick_count())
}

/// UI-07: width x depth in studs and height in plates.
pub fn brick_size(def: &BrickDef) -> String {
    let size = def.size;
    let plates = if size.height == 1.0 { "plate" } else { "plates" };
    format!("{} × {} studs, {} {plates}", size.width, size.depth, size.height)
}

/// C-07: the direction of the held brick.
pub fn rotation(state: &GameState) -> String {
    let angles = state.rot.angles();
    format!("yaw {}°, pitch {}°, roll {}°", angles.yaw, angles.pitch, angles.roll)
}

/// UI-07: if something is in the way of the held brick. While the mouse is free, no
/// tool examines this.
pub fn placement<'a>(state: &GameState, status: &'a ToolStatus) -> &'a str {
    match &status.label {
        _ if !state.accepts_game_input() => "–",
        Some(label) => label,
        None if status.out_of_reach => "Too far away",
        None => "Free",
    }
}

/// One line of the help.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HelpLine {
    /// The texts of the keys.
    pub keys: Vec<String>,
    /// What they do.
    pub text: &'static str,
}

/// UI-06: the shortcuts for the current tool. `label` gives the text on the key of an
/// action for the keyboard of the player (B-08).
pub fn tool_help(state: &GameState, label: impl Fn(Action) -> String) -> Vec<HelpLine> {
    let mut lines = Vec::new();
    let mut line = |actions: &[Action], more: &[&str], text| {
        let keys = actions.iter().map(|action| label(*action));
        lines.push(HelpLine {
            keys: keys.chain(more.iter().map(|k| k.to_string())).collect(),
            text,
        });
    };
    use Action::*;
    match state.active_tool() {
        Some(ToolId::Terrain) => {
            line(&[Primary], &[], "Place a block, or drag to fill an area");
            line(&[Secondary], &[], "Dig a block, or drag to clear an area");
            line(&[BoxHeight], &[], "Hold in a drag: change the height");
            line(&[], &["Other button"], "Cancel the drag");
            line(&[ToolTerrain], &[], "Studs or smooth tiles");
        }
        Some(ToolId::Brick) => {
            line(&[Primary], &[], "Place the brick");
            line(&[Secondary], &[], "Delete a brick");
            line(&[RotateLeft, RotateRight], &["←", "→"], "Turn");
            line(&[TiltForward, TiltBack], &[], "Tilt");
            line(&[SnapNearer, SnapFarther], &["Wheel"], "Set the distance");
            line(&[SnapAuto], &["Middle click"], "Automatic distance");
        }
        Some(ToolId::Paint) => {
            line(&[Primary], &[], "Hold to paint blocks and bricks");
            line(&[ToolPaint], &[], "Back to the last tool");
        }
        Some(ToolId::Delete) => {
            line(&[Primary], &[], "Delete a brick");
            line(&[ToolDelete], &[], "Back to the last tool");
        }
        // The Object Control box has the help for this (REM-02).
        None => {}
    }
    lines
}

/// UI-06: the shortcuts that work with each tool in the world.
pub fn general_help(state: &GameState, label: impl Fn(Action) -> String) -> Vec<HelpLine> {
    if state.place != Place::World {
        return Vec::new();
    }
    use Action::*;
    let forward = label(MoveForward);
    let mut lines: Vec<HelpLine> = [
        (&[PickBrick, PickColor][..], "Bricks, colors"),
        (&[ToolTerrain, ToolBrick], "Terrain tool, Brick tool"),
        (&[ToolPaint, ToolDelete], "Paint, delete bricks"),
        (&[Studio, Remote], "Object studio, control an object"),
        (&[MoveForward, MoveLeft, MoveBack, MoveRight], "Fly"),
        (&[MoveUp, MoveDown], "Fly up, down"),
    ]
    .into_iter()
    .map(|(actions, text)| HelpLine { keys: actions.iter().map(|a| label(*a)).collect(), text })
    .collect();
    lines.push(HelpLine { keys: vec![forward.clone(), forward], text: "Push two times: fly fast" });
    lines.push(HelpLine { keys: vec![label(Home)], text: "Back to the start point" });
    lines.push(HelpLine { keys: vec![label(Cancel)], text: "Free the mouse, show the settings" });
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use brick_core::glam::DVec3;
    use brick_core::rot::Axis;
    use brick_core::world::ObjectId;

    fn code(action: Action) -> String {
        action.bindings()[0].to_string()
    }

    #[test]
    fn ui_02_shows_the_position_and_the_tool_with_its_mode() {
        let pose = CameraPose { pos: DVec3::new(-1.0, 800.0, 41.0), yaw: 0.0, pitch: 0.0 };
        assert_eq!(position(&pose), "-1 / 2, height 100");
        let mut state = GameState::default();
        assert_eq!(tool_name(&state), "Terrain, studs");
        state.tile_mode = true;
        assert_eq!(tool_name(&state), "Terrain, smooth tiles");
        state.tool = ToolId::Delete;
        assert_eq!(tool_name(&state), "Delete");
    }

    #[test]
    fn ui_07_the_brick_count_of_the_world_has_no_studio_bricks() {
        use brick_core::colors::ColorId;
        use brick_core::glam::IVec3;
        use brick_core::rot::Rot;
        use brick_core::world::BrickInit;

        let pack = brick_fixtures::fixture_pack();
        let part = pack.parts().next().unwrap();
        let mut world = World::new();
        let brick = |frame| BrickInit {
            part,
            color: ColorId::RED,
            pos: IVec3::ZERO,
            rot: Rot::IDENTITY,
            frame,
        };
        world.add_brick(brick(Frame::World)).unwrap();
        world.add_brick(brick(Frame::Studio)).unwrap();
        assert_eq!(brick_counts(&world), "1, scenery 0");
        // OBJ-09: the bricks of a spawned object are in the world.
        world.spawn_studio(DVec3::ZERO, brick_core::glam::DQuat::IDENTITY).unwrap();
        assert_eq!(brick_counts(&world), "2, scenery 0");
    }

    #[test]
    fn g_16_the_render_distance_has_chunks_and_studs() {
        assert_eq!(render_distance(8), "8 chunks, 256 studs");
    }

    #[test]
    fn ui_07_and_c_07_show_the_held_brick() {
        let pack = brick_fixtures::fixture_pack();
        let plate = pack.bricks().iter().find(|def| def.size.height == 1.0).unwrap();
        assert!(brick_size(plate).ends_with("studs, 1 plate"), "{}", brick_size(plate));
        let mut state = GameState::default();
        state.turn_held(Axis::PY, 1);
        assert_eq!(rotation(&state), "yaw 90°, pitch 0°, roll 0°");
        assert_eq!(placement(&state, &ToolStatus::default()), "–", "the mouse is free");
        state.pointer_locked = true;
        assert_eq!(placement(&state, &ToolStatus::default()), "Free");
        let blocked = ToolStatus { label: Some("Blocked".into()), ..ToolStatus::default() };
        assert_eq!(placement(&state, &blocked), "Blocked");
    }

    #[test]
    fn snp_10_shows_the_distance() {
        assert_eq!(snap(SnapMode::Auto), "Automatic");
        assert_eq!(snap(SnapMode::Manual { distance_studs: 6.25 }), "6.25 studs away");
    }

    #[test]
    fn ui_06_the_help_is_different_for_each_tool_and_has_the_keys_of_the_player() {
        let mut helps = Vec::new();
        for tool in ToolId::ALL {
            let state = GameState { tool, ..GameState::default() };
            let help = tool_help(&state, code);
            assert!(!help.is_empty() && !helps.contains(&help));
            helps.push(help);
        }
        let brick = GameState { tool: ToolId::Brick, ..GameState::default() };
        let german = |action| if action == Action::SnapNearer { "Ü".into() } else { code(action) };
        let help = tool_help(&brick, german);
        assert!(help.iter().any(|line| line.keys[0] == "Ü"));
    }

    #[test]
    fn rem_04_no_help_for_tools_during_remote_control() {
        let mut state = GameState { pointer_locked: true, ..GameState::default() };
        assert!(!general_help(&state, code).is_empty());
        assert!(state.enter_remote(ObjectId(1)));
        assert!(tool_help(&state, code).is_empty() && general_help(&state, code).is_empty());
    }
}
