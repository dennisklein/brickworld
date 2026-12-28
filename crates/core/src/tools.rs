//! The contract for tools, and the host that gives them input.
//!
//! A tool is the code behind one [`ToolId`]: `brick-terrain` brings the Terrain tool
//! and `brick-tools` brings Brick, Paint and Delete. The [`ToolHost`] handles the keys
//! that are the same everywhere (tools and pickers) and sends all other actions to
//! the active tool.

use crate::game::Game;
use crate::input::{Action, ActionEvent, ActionPhase};
use crate::state::{PickerId, Place, ToolId};

/// C-06: each tool has its own crosshair shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrosshairShape {
    /// Terrain.
    Plus,
    /// Brick.
    Square,
    /// Paint: a filled drop in the selected color with a white edge.
    Drop,
    /// Delete: a red X.
    Cross,
}

impl ToolId {
    /// C-06: the crosshair of the tool.
    pub const fn crosshair(self) -> CrosshairShape {
        match self {
            ToolId::Terrain => CrosshairShape::Plus,
            ToolId::Brick => CrosshairShape::Square,
            ToolId::Paint => CrosshairShape::Drop,
            ToolId::Delete => CrosshairShape::Cross,
        }
    }
}

/// What the crosshair shows for the active tool.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToolStatus {
    /// Text below the crosshair: "Blocked", "No connection" (C-06) or a box size (G-11).
    pub label: Option<String>,
    /// G-11: the box of a drag is at its limit, so the label is yellow.
    pub at_limit: bool,
    /// G-13: the target is too far away, so the crosshair is pale.
    pub out_of_reach: bool,
}

/// The code behind one tool. All methods get the full game.
pub trait Tool {
    /// Which tool this is.
    fn id(&self) -> ToolId;
    /// The tool starts to get input.
    fn activate(&mut self, _game: &mut Game) {}
    /// The tool stops to get input: a different tool started, a picker opened, the
    /// browser freed the mouse or the place changed. A drag in progress must be
    /// cancelled here (TER-06, C-10, B-04), and the ghost and overlays removed.
    fn deactivate(&mut self, _game: &mut Game) {}
    /// An action while the tool is active. Tool keys and picker keys do not come here.
    fn action(&mut self, _game: &mut Game, _event: &ActionEvent) {}
    /// Each frame while the tool is active. `dt` is in seconds.
    fn update(&mut self, _game: &mut Game, _dt: f64) {}
    /// What the crosshair shows.
    fn status(&self) -> ToolStatus {
        ToolStatus::default()
    }
}

/// Holds the tools and gives the input of each frame to the right one.
#[derive(Default)]
pub struct ToolHost {
    tools: Vec<Box<dyn Tool>>,
    /// The active tool and the place in which it became active.
    current: Option<(usize, Place)>,
}

impl ToolHost {
    /// A host without tools.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a tool. It panics if the host has a tool with this id already.
    pub fn register(&mut self, tool: Box<dyn Tool>) {
        assert!(self.tools.iter().all(|t| t.id() != tool.id()), "tool registered two times");
        self.tools.push(tool);
    }

    /// The id of the tool that gets input now.
    pub fn active(&self) -> Option<ToolId> {
        self.current.map(|(index, _)| self.tools[index].id())
    }

    /// One frame: handles the tool and picker keys, activates the tool of the state,
    /// sends it the other actions and updates it. Then `game.tool_status` is current.
    pub fn update(&mut self, game: &mut Game, dt: f64) {
        self.sync(game);
        let events = game.input.events.clone();
        for event in &events {
            if !self.handle_shared_key(game, event)
                && let Some((index, _)) = self.current
            {
                self.tools[index].action(game, event);
            }
            self.sync(game);
        }
        if let Some((index, _)) = self.current {
            self.tools[index].update(game, dt);
        }
        // A tool can change the state, for example the place.
        self.sync(game);
        game.tool_status = self.current.map(|(i, _)| self.tools[i].status()).unwrap_or_default();
    }

    /// True if the event was a tool key, a picker key or Esc for a picker.
    fn handle_shared_key(&mut self, game: &mut Game, event: &ActionEvent) -> bool {
        let tool = match event.action {
            Action::ToolTerrain => Some(ToolId::Terrain),
            Action::ToolBrick => Some(ToolId::Brick),
            Action::ToolPaint => Some(ToolId::Paint),
            Action::ToolDelete => Some(ToolId::Delete),
            _ => None,
        };
        let picker = match event.action {
            Action::PickBrick => Some(PickerId::Brick),
            Action::PickColor => Some(PickerId::Color),
            _ => None,
        };
        let press = event.phase == ActionPhase::Press;
        if let Some(tool) = tool {
            if press {
                game.state.press_tool(tool);
            }
        } else if let Some(picker) = picker {
            if press {
                game.state.toggle_picker(picker);
            }
        } else if event.action == Action::Cancel && press && game.state.picker.is_some() {
            // CAM-08: Esc closes a picker first.
            game.state.close_picker();
        } else {
            return false;
        }
        true
    }

    /// Makes the tool of the state the active one. A tool that stays active across a
    /// change of the place is stopped and started again, so it drops what it held.
    fn sync(&mut self, game: &mut Game) {
        // A tool can change the state in `deactivate` or `activate`, so repeat until
        // the active tool agrees with the state.
        for _ in 0..4 {
            let id = if game.state.accepts_game_input() { game.state.active_tool() } else { None };
            let wanted = id
                .and_then(|id| self.tools.iter().position(|tool| tool.id() == id))
                .map(|index| (index, game.state.place));
            if wanted == self.current {
                return;
            }
            if let Some((index, _)) = self.current.take() {
                self.tools[index].deactivate(game);
            } else if let Some((index, place)) = wanted {
                self.current = Some((index, place));
                self.tools[index].activate(game);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::BrickPack;
    use std::cell::RefCell;
    use std::rc::Rc;

    type Log = Rc<RefCell<Vec<String>>>;

    struct Probe(ToolId, Log);

    impl Tool for Probe {
        fn id(&self) -> ToolId {
            self.0
        }
        fn activate(&mut self, _game: &mut Game) {
            self.1.borrow_mut().push(format!("+{:?}", self.0));
        }
        fn deactivate(&mut self, _game: &mut Game) {
            self.1.borrow_mut().push(format!("-{:?}", self.0));
        }
        fn action(&mut self, _game: &mut Game, event: &ActionEvent) {
            self.1.borrow_mut().push(format!("{:?}:{:?}", self.0, event.action));
        }
        fn status(&self) -> ToolStatus {
            ToolStatus { label: Some(format!("{:?}", self.0)), ..ToolStatus::default() }
        }
    }

    fn setup() -> (Game, ToolHost, Log) {
        let mut game = Game::null(Rc::new(BrickPack::default()));
        game.state.pointer_locked = true;
        let log = Log::default();
        let mut host = ToolHost::new();
        host.register(Box::new(Probe(ToolId::Terrain, log.clone())));
        host.register(Box::new(Probe(ToolId::Brick, log.clone())));
        (game, host, log)
    }

    /// One frame with these key presses.
    fn frame(game: &mut Game, host: &mut ToolHost, actions: &[Action]) {
        actions.iter().for_each(|action| game.input.press(*action));
        host.update(game, 0.016);
        game.input.end_frame();
    }

    #[test]
    fn activates_the_tool_of_the_state_and_changes_it_with_the_tool_keys() {
        let (mut game, mut host, log) = setup();
        frame(&mut game, &mut host, &[]);
        assert_eq!(host.active(), Some(ToolId::Terrain));
        frame(&mut game, &mut host, &[Action::ToolBrick, Action::Primary]);
        assert_eq!(*log.borrow(), ["+Terrain", "-Terrain", "+Brick", "Brick:Primary"]);
        assert_eq!(game.tool_status.label.as_deref(), Some("Brick"));
    }

    #[test]
    fn ui_08_stops_the_tool_while_a_picker_is_open_or_the_mouse_is_free() {
        let (mut game, mut host, log) = setup();
        frame(&mut game, &mut host, &[Action::PickColor, Action::Primary]);
        assert_eq!(host.active(), None);
        assert_eq!(game.tool_status, ToolStatus::default());
        // CAM-08: Esc closes the picker first.
        frame(&mut game, &mut host, &[Action::Cancel]);
        assert_eq!((game.state.picker, host.active()), (None, Some(ToolId::Terrain)));
        game.state.pointer_locked = false;
        frame(&mut game, &mut host, &[]);
        assert_eq!(*log.borrow(), ["+Terrain", "-Terrain", "+Terrain", "-Terrain"]);
    }

    #[test]
    fn cam_08_sends_esc_to_the_tool_when_no_picker_is_open() {
        let (mut game, mut host, log) = setup();
        frame(&mut game, &mut host, &[Action::Cancel]);
        assert!(log.borrow().contains(&"Terrain:Cancel".to_string()));
    }

    #[test]
    fn stops_and_starts_a_tool_that_stays_active_across_a_change_of_the_place() {
        let (mut game, mut host, log) = setup();
        frame(&mut game, &mut host, &[Action::ToolBrick]);
        log.borrow_mut().clear();
        game.state.toggle_studio();
        frame(&mut game, &mut host, &[]);
        assert_eq!(*log.borrow(), ["-Brick", "+Brick"]);
    }

    #[test]
    fn has_no_active_tool_for_a_tool_that_is_not_registered() {
        let (mut game, mut host, _log) = setup();
        frame(&mut game, &mut host, &[Action::ToolPaint]);
        assert_eq!((game.state.tool, host.active()), (ToolId::Paint, None));
    }
}
