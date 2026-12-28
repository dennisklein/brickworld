//! The game state for tools and modes, and the rules that change it.
//!
//! PLACES. The game has three places: the world, the studio and remote control.
//! TOOLS. One tool is active at a time (G-08): Terrain, Brick, Paint or Delete.
//!
//! All modules read this state. They change it only with the methods of
//! [`GameState`], so each rule has one implementation. Brick, object and terrain data
//! are not here: see [`crate::world`] and [`crate::terrain`].
//!
//! A module that must react to a change keeps a copy of the fields that it needs and
//! compares them in its update.

use crate::colors::ColorId;
use crate::pack::{BrickPack, PartIndex};
use crate::rot::{Axis, Rot};
use crate::snap::SnapMode;
use crate::units::{
    RECENT_BRICK_COUNT, RENDER_DISTANCE_DEFAULT, RENDER_DISTANCE_MAX, RENDER_DISTANCE_MIN,
    SNAP_DISTANCE_MAX_STUDS, SNAP_DISTANCE_MIN_STUDS, SNAP_KEY_STEP_STUDS,
};
use crate::world::ObjectId;

/// Where the player is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// The world.
    World,
    /// The object studio (OBJ-02).
    Studio,
    /// Remote control of an object (REM-01).
    Remote(ObjectId),
}

/// A tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToolId {
    /// Places and deletes terrain blocks.
    Terrain,
    /// Places bricks.
    Brick,
    /// Paints blocks and bricks.
    Paint,
    /// Deletes bricks.
    Delete,
}

impl ToolId {
    /// All tools.
    pub const ALL: [ToolId; 4] = [ToolId::Terrain, ToolId::Brick, ToolId::Paint, ToolId::Delete];

    /// True for the tools that build: Terrain and Brick.
    pub const fn is_build_tool(self) -> bool {
        matches!(self, ToolId::Terrain | ToolId::Brick)
    }
}

/// A full-screen picker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickerId {
    /// The brick picker (CAT-05).
    Brick,
    /// The color picker (COL-03).
    Color,
}

/// What the player sets in the panel. G-24: the game keeps it across restarts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// UI-03, in chunks.
    pub render_distance: u32,
    /// UI-04.
    pub block_seams: bool,
    /// UI-05, C-08.
    pub alternating_colors: bool,
    /// C-05: false is the blue sky. True is the night sky with stars.
    pub night_sky: bool,
    /// G-25: 0 to 1.
    pub volume: f32,
    /// G-25: 1 is the usual speed.
    pub mouse_sensitivity: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            render_distance: RENDER_DISTANCE_DEFAULT,
            block_seams: false,
            alternating_colors: false,
            night_sky: false,
            volume: 0.8,
            mouse_sensitivity: 1.0,
        }
    }
}

impl Settings {
    /// The same settings with each value in its permitted range.
    pub fn clamped(self) -> Self {
        let or = |value: f32, fallback: f32| if value.is_finite() { value } else { fallback };
        Self {
            render_distance: self.render_distance.clamp(RENDER_DISTANCE_MIN, RENDER_DISTANCE_MAX),
            volume: or(self.volume, 0.8).clamp(0.0, 1.0),
            mouse_sensitivity: or(self.mouse_sensitivity, 1.0).clamp(0.1, 4.0),
            ..self
        }
    }
}

/// G-24: what the game keeps across restarts and across worlds. It is not in the
/// world file. The save module stores it in the browser. Bricks are part id texts,
/// because a part index is valid only for one session.
#[derive(Clone, Debug, PartialEq)]
pub struct Preferences {
    /// The settings of the panel.
    pub settings: Settings,
    /// The tool in the world.
    pub tool: ToolId,
    /// The last build tool.
    pub build_tool: ToolId,
    /// WLD-07.
    pub tile_mode: bool,
    /// The held brick.
    pub part: Option<String>,
    /// The selected color.
    pub color: ColorId,
    /// G-18: the last bricks that the player used. The newest is first.
    pub recent_parts: Vec<String>,
}

/// The state of tools and modes.
#[derive(Clone, Debug, PartialEq)]
pub struct GameState {
    /// Where the player is.
    pub place: Place,
    /// The tool in the world.
    pub tool: ToolId,
    /// The build tool that P or R goes back to (G-08): Terrain or Brick.
    pub build_tool: ToolId,
    /// OBJ-07: the tool in the studio: Brick, or Delete while the remove switch is on.
    pub studio_tool: ToolId,
    /// WLD-07: new terrain blocks are smooth tiles.
    pub tile_mode: bool,
    /// The open picker.
    pub picker: Option<PickerId>,
    /// The browser gave the mouse to the game (CAM-05). The input module sets it.
    pub pointer_locked: bool,
    /// B-06: a different tab has the world. This tab cannot build. The save module
    /// sets it.
    pub read_only: bool,
    /// The held brick. `None` until the brick pack is there.
    pub part: Option<PartIndex>,
    /// The direction of the held brick, relative to the frame that it joins.
    pub rot: Rot,
    /// The selected color.
    pub color: ColorId,
    /// SNP-09, SNP-10.
    pub snap: SnapMode,
    /// G-18: the last bricks that the player used. The newest is first.
    pub recent_parts: Vec<PartIndex>,
    /// The settings of the panel.
    pub settings: Settings,
}

impl Default for GameState {
    fn default() -> Self {
        Self {
            place: Place::World,
            tool: ToolId::Terrain,
            build_tool: ToolId::Terrain,
            studio_tool: ToolId::Brick,
            tile_mode: false,
            picker: None,
            pointer_locked: false,
            read_only: false,
            part: None,
            rot: Rot::IDENTITY,
            color: ColorId::RED,
            snap: SnapMode::Auto,
            recent_parts: Vec::new(),
            settings: Settings::default(),
        }
    }
}

impl GameState {
    // ---- What is active ----

    /// The tool that gets the mouse buttons. Remote control has no tool (REM-04).
    pub fn active_tool(&self) -> Option<ToolId> {
        match self.place {
            Place::World => Some(self.tool),
            Place::Studio => Some(self.studio_tool),
            Place::Remote(_) => None,
        }
    }

    /// UI-08: movement, tools and remote control get input only when this is true.
    pub fn accepts_game_input(&self) -> bool {
        self.pointer_locked && self.picker.is_none()
    }

    /// True when a click can change the world.
    pub fn can_build(&self) -> bool {
        self.accepts_game_input() && !self.read_only
    }

    /// The object that the player controls.
    pub fn remote_object(&self) -> Option<ObjectId> {
        match self.place {
            Place::Remote(id) => Some(id),
            _ => None,
        }
    }

    // ---- Tools (G-08) ----

    /// The player pushed the key of a tool.
    ///
    /// World: T starts Terrain, and T again sets tile mode (TER-01). F starts Brick.
    /// P and R start Paint and Delete, and the same key again goes back to the last
    /// build tool. Studio: F and R select place and remove. Remote control, an open
    /// picker and a free mouse ignore the keys (REM-04, UI-08).
    pub fn press_tool(&mut self, tool: ToolId) {
        if !self.accepts_game_input() {
            return;
        }
        match self.place {
            Place::Remote(_) => {}
            Place::Studio => match tool {
                ToolId::Brick => self.studio_tool = ToolId::Brick,
                ToolId::Delete => {
                    self.studio_tool = if self.studio_tool == ToolId::Delete {
                        ToolId::Brick
                    } else {
                        ToolId::Delete
                    };
                }
                ToolId::Terrain | ToolId::Paint => {}
            },
            Place::World if tool.is_build_tool() => {
                if tool == ToolId::Terrain && self.tool == ToolId::Terrain {
                    self.tile_mode = !self.tile_mode;
                }
                self.tool = tool;
                self.build_tool = tool;
            }
            Place::World => self.tool = if self.tool == tool { self.build_tool } else { tool },
        }
    }

    /// OBJ-04: the remove switch of the studio panel. The player uses it while the mouse
    /// is free, so it works then too.
    pub fn set_studio_remove(&mut self, on: bool) {
        self.studio_tool = if on { ToolId::Delete } else { ToolId::Brick };
    }

    // ---- Pickers (CAT-05, COL-03, UI-08) ----

    /// The key of a picker opens it, and the same key closes it (B-04).
    pub fn toggle_picker(&mut self, picker: PickerId) {
        if !matches!(self.place, Place::Remote(_)) {
            self.picker = if self.picker == Some(picker) { None } else { Some(picker) };
        }
    }

    /// Closes the open picker.
    pub fn close_picker(&mut self) {
        self.picker = None;
    }

    /// CAT-05: a click on a brick selects it, starts the Brick tool and closes the
    /// picker. G-18: the brick goes to the front of the recently used bricks.
    pub fn choose_part(&mut self, part: PartIndex) {
        self.part = Some(part);
        self.picker = None;
        match self.place {
            Place::World => {
                self.tool = ToolId::Brick;
                self.build_tool = ToolId::Brick;
            }
            Place::Studio => self.studio_tool = ToolId::Brick,
            Place::Remote(_) => {}
        }
        self.recent_parts.retain(|p| *p != part);
        self.recent_parts.insert(0, part);
        self.recent_parts.truncate(RECENT_BRICK_COUNT);
    }

    /// COL-03: a click on a color selects it and closes the picker.
    pub fn choose_color(&mut self, color: ColorId) {
        self.color = color;
        self.picker = None;
    }

    // ---- Held brick (PRT-05, PRT-06) and snap distance (SNP-10, SNP-11) ----

    /// Turns the held brick about an axis of the frame that it joins.
    pub fn turn_held(&mut self, axis: Axis, quarter_turns: i32) {
        self.rot = self.rot.turned(axis, quarter_turns);
    }

    /// Changes the manual snap distance. From automatic snap, the change starts at
    /// `auto_distance_studs`: the distance at which the brick is now.
    pub fn step_snap(&mut self, delta_studs: f64, auto_distance_studs: f64) {
        let from = match self.snap {
            SnapMode::Manual { distance_studs } => distance_studs,
            SnapMode::Auto => auto_distance_studs,
        };
        let stepped = ((from + delta_studs) / SNAP_KEY_STEP_STUDS).round() * SNAP_KEY_STEP_STUDS;
        let distance_studs = stepped.clamp(SNAP_DISTANCE_MIN_STUDS, SNAP_DISTANCE_MAX_STUDS);
        self.snap = SnapMode::Manual { distance_studs };
    }

    /// SNP-11: back to automatic snap.
    pub fn snap_auto(&mut self) {
        self.snap = SnapMode::Auto;
    }

    // ---- Places (OBJ-02, G-09, REM-01, REM-09) ----

    /// G-09: the key O opens and leaves the studio. The build stays.
    pub fn toggle_studio(&mut self) {
        self.place = match self.place {
            Place::World => Place::Studio,
            Place::Studio => Place::World,
            remote => return self.place = remote,
        };
        self.picker = None;
    }

    /// REM-01: remote control starts only in the world. True if it started.
    pub fn enter_remote(&mut self, object: ObjectId) -> bool {
        let ok = self.place == Place::World && self.picker.is_none();
        if ok {
            self.place = Place::Remote(object);
        }
        ok
    }

    /// REM-09: back to the world.
    pub fn leave_remote(&mut self) {
        if matches!(self.place, Place::Remote(_)) {
            self.place = Place::World;
        }
    }

    // ---- Settings and preferences (G-24) ----

    /// Sets the settings and keeps each value in its permitted range.
    pub fn set_settings(&mut self, settings: Settings) {
        self.settings = settings.clamped();
    }

    /// What the save module stores in the browser.
    pub fn preferences(&self, pack: &BrickPack) -> Preferences {
        let id = |part: PartIndex| pack.get(part).map(|def| def.id.clone());
        Preferences {
            settings: self.settings,
            tool: self.tool,
            build_tool: self.build_tool,
            tile_mode: self.tile_mode,
            part: self.part.and_then(id),
            color: self.color,
            recent_parts: self.recent_parts.iter().copied().filter_map(id).collect(),
        }
    }

    /// Puts stored preferences into the state. The data comes from browser storage,
    /// so each value is examined: a brick that the pack does not have is ignored.
    pub fn apply_preferences(&mut self, prefs: &Preferences, pack: &BrickPack) {
        self.settings = prefs.settings.clamped();
        self.build_tool =
            if prefs.build_tool.is_build_tool() { prefs.build_tool } else { ToolId::Terrain };
        self.tool = prefs.tool;
        if self.tool.is_build_tool() {
            self.build_tool = self.tool;
        }
        self.tile_mode = prefs.tile_mode;
        self.color = prefs.color;
        if let Some(part) = prefs.part.as_deref().and_then(|id| pack.find(id)) {
            self.part = Some(part);
        }
        self.recent_parts = prefs.recent_parts.iter().filter_map(|id| pack.find(id)).collect();
        self.recent_parts.dedup();
        self.recent_parts.truncate(RECENT_BRICK_COUNT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playing() -> GameState {
        GameState { pointer_locked: true, ..GameState::default() }
    }

    fn press(tools: &[ToolId]) -> GameState {
        let mut state = playing();
        tools.iter().for_each(|tool| state.press_tool(*tool));
        state
    }

    use ToolId::{Brick, Delete, Paint, Terrain};

    #[test]
    fn g_08_starts_each_tool_from_each_other_tool_with_one_key() {
        for from in ToolId::ALL {
            for to in ToolId::ALL.into_iter().filter(|to| *to != from) {
                let mut state = GameState { tool: from, ..playing() };
                state.press_tool(to);
                assert_eq!(state.tool, to);
            }
        }
    }

    #[test]
    fn ter_01_sets_tile_mode_with_t_again_only_in_the_terrain_tool() {
        assert!(!press(&[Brick, Terrain]).tile_mode);
        assert!(press(&[Brick, Terrain, Terrain]).tile_mode);
        assert!(!press(&[Brick, Terrain, Terrain, Terrain]).tile_mode);
    }

    #[test]
    fn g_08_goes_back_to_the_last_build_tool_with_p_or_r_again() {
        assert_eq!(press(&[Brick, Paint, Paint]).tool, Brick);
        assert_eq!(press(&[Terrain, Delete, Delete]).tool, Terrain);
        assert_eq!(press(&[Brick, Paint, Delete, Delete]).tool, Brick);
    }

    #[test]
    fn obj_07_has_only_place_and_remove_in_the_studio() {
        let mut state = press(&[Paint]);
        state.toggle_studio();
        assert_eq!(state.active_tool(), Some(Brick));
        state.press_tool(Paint);
        state.press_tool(Terrain);
        assert_eq!(state.active_tool(), Some(Brick));
        state.press_tool(Delete);
        assert_eq!(state.active_tool(), Some(Delete));
        state.toggle_studio();
        // The tool of the world is there again after the studio.
        assert_eq!(state.active_tool(), Some(Paint));
        state.toggle_studio();
        state.press_tool(Delete);
        assert_eq!(state.active_tool(), Some(Brick));
    }

    #[test]
    fn rem_04_and_ui_08_ignore_tool_keys_when_the_game_has_no_input() {
        let mut remote = playing();
        assert!(remote.enter_remote(ObjectId(5)));
        let before = remote.clone();
        remote.press_tool(Brick);
        remote.toggle_picker(PickerId::Brick);
        remote.toggle_studio();
        assert_eq!(remote, before);
        assert_eq!(remote.active_tool(), None);
        assert_eq!(remote.remote_object(), Some(ObjectId(5)));

        let mut picker = playing();
        picker.toggle_picker(PickerId::Color);
        picker.press_tool(Brick);
        assert_eq!(picker.tool, Terrain);

        let mut free_mouse = GameState::default();
        free_mouse.press_tool(Terrain);
        free_mouse.press_tool(Brick);
        assert_eq!((free_mouse.tool, free_mouse.tile_mode), (Terrain, false));
    }

    #[test]
    fn ui_08_a_picker_opens_and_closes_with_its_key_and_stops_game_input() {
        let mut state = playing();
        assert!(state.accepts_game_input() && state.can_build());
        state.toggle_picker(PickerId::Brick);
        assert!(!state.accepts_game_input());
        state.toggle_picker(PickerId::Color);
        assert_eq!(state.picker, Some(PickerId::Color));
        state.toggle_picker(PickerId::Color);
        assert_eq!(state.picker, None);
        state.read_only = true;
        assert!(state.accepts_game_input() && !state.can_build());
    }

    #[test]
    fn cat_05_and_g_18_select_a_brick_and_keep_the_last_8() {
        let mut state = press(&[Paint]);
        state.toggle_picker(PickerId::Brick);
        (0..10).for_each(|i| state.choose_part(PartIndex(i)));
        state.choose_part(PartIndex(5));
        assert_eq!((state.part, state.picker, state.tool), (Some(PartIndex(5)), None, Brick));
        let recent: Vec<u16> = state.recent_parts.iter().map(|p| p.0).collect();
        assert_eq!(recent, [5, 9, 8, 7, 6, 4, 3, 2]);
    }

    #[test]
    fn prt_05_turns_the_held_brick_in_90_degree_steps() {
        let mut state = playing();
        state.turn_held(Axis::PY, 1);
        assert_eq!(state.rot.index(), 1);
        state.turn_held(Axis::PY, -1);
        assert_eq!(state.rot, Rot::IDENTITY);
    }

    #[test]
    fn snp_10_keeps_the_manual_distance_from_half_a_stud_to_64_studs() {
        let mut state = playing();
        state.step_snap(0.5, 6.1);
        assert_eq!(state.snap, SnapMode::Manual { distance_studs: 6.5 });
        state.step_snap(-100.0, 0.0);
        assert_eq!(state.snap, SnapMode::Manual { distance_studs: 0.5 });
        state.step_snap(100.0, 0.0);
        assert_eq!(state.snap, SnapMode::Manual { distance_studs: 64.0 });
        state.snap_auto();
        assert_eq!(state.snap, SnapMode::Auto);
    }

    #[test]
    fn rem_01_goes_to_remote_control_only_from_the_world() {
        let mut state = playing();
        state.toggle_studio();
        assert!(!state.enter_remote(ObjectId(7)));
        state.toggle_studio();
        assert!(state.enter_remote(ObjectId(7)));
        state.leave_remote();
        assert_eq!(state.place, Place::World);
    }

    #[test]
    fn g_24_keeps_settings_tool_color_and_brick_and_examines_stored_data() {
        let pack = BrickPack::default();
        let mut state = press(&[Terrain, Paint]);
        state.color = ColorId::GRAY;
        state.set_settings(Settings { render_distance: 12, night_sky: true, ..state.settings });
        let mut loaded = GameState::default();
        loaded.apply_preferences(&state.preferences(&pack), &pack);
        assert_eq!(loaded.preferences(&pack), state.preferences(&pack));
        assert!(loaded.settings.night_sky && loaded.tile_mode);

        let bad = Preferences {
            settings: Settings {
                render_distance: 900,
                volume: f32::NAN,
                mouse_sensitivity: -3.0,
                ..state.settings
            },
            build_tool: Paint,
            part: Some("gone".into()),
            recent_parts: vec!["gone".into()],
            ..state.preferences(&pack)
        };
        loaded.apply_preferences(&bad, &pack);
        assert_eq!(loaded.settings.render_distance, 16);
        assert_eq!((loaded.settings.volume, loaded.settings.mouse_sensitivity), (0.8, 0.1));
        assert_eq!((loaded.build_tool, loaded.part, loaded.recent_parts.len()), (Terrain, None, 0));
    }

    #[test]
    fn obj_04_the_remove_switch_works_with_a_free_mouse() {
        let mut state = GameState { place: Place::Studio, ..GameState::default() };
        state.set_studio_remove(true);
        assert_eq!(state.active_tool(), Some(ToolId::Delete));
        state.set_studio_remove(false);
        assert_eq!(state.active_tool(), Some(ToolId::Brick));
    }
}
