//! Input actions and their keys. The `brick-input` crate implements [`InputSource`].
//!
//! Game code never reads keys. It reads actions, so each key is defined only here.
//!
//! Rules for the implementation:
//! - B-08: a key is a `KeyboardEvent.code`, the position of the key, not its letter.
//! - B-03: the game never uses Ctrl or Alt.
//! - CAM-05: the click that captures the mouse is not an action.
//! - CAM-06: when the page loses the focus, each held action gets a release.
//! - B-10: in the game area, the context menu, the middle-button scroll and the page
//!   scroll of Space and the arrow keys are off.
//! - B-04: the browser owns Esc. When the browser frees the mouse, the implementation
//!   sends `Cancel` and sets `pointer_locked` in the game state to false.

use crate::state::GameState;
use crate::units::HOLD_TO_CONFIRM_SECONDS;

/// Something that the player can do with a key or a mouse button.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Action {
    /// Flight of the camera and of a controlled object (CAM-01, REM-06).
    MoveForward,
    /// See `MoveForward`.
    MoveBack,
    /// See `MoveForward`.
    MoveLeft,
    /// See `MoveForward`.
    MoveRight,
    /// See `MoveForward`.
    MoveUp,
    /// B-03: Shift flies down.
    MoveDown,
    /// Left mouse button. Its effect depends on the tool.
    Primary,
    /// Right mouse button. Its effect depends on the tool.
    Secondary,
    /// G-08: starts the Terrain tool, or sets tile mode.
    ToolTerrain,
    /// G-08: starts the Brick tool.
    ToolBrick,
    /// G-08: starts or stops Paint.
    ToolPaint,
    /// G-08: starts or stops Delete.
    ToolDelete,
    /// CAT-05: opens or closes the brick picker.
    PickBrick,
    /// COL-03: opens or closes the color picker.
    PickColor,
    /// PRT-05.
    RotateLeft,
    /// PRT-05.
    RotateRight,
    /// PRT-06.
    TiltForward,
    /// PRT-06.
    TiltBack,
    /// SNP-10.
    SnapNearer,
    /// SNP-10.
    SnapFarther,
    /// SNP-11.
    SnapAuto,
    /// TER-08: hold during a terrain drag to set the height of the box.
    BoxHeight,
    /// OBJ-02, G-09: opens or leaves the studio.
    Studio,
    /// OBJ-09: spawns the studio build.
    Confirm,
    /// REM-01, REM-09: takes or releases control of an object.
    Remote,
    /// G-27: parks the controlled object.
    Park,
    /// G-26: hold to remove the controlled object.
    RemoveObject,
    /// G-28: goes to the start point.
    Home,
    /// CAM-08, B-04: Esc.
    Cancel,
}

/// A `KeyboardEvent.code`, a mouse button or a wheel direction.
pub type Binding = &'static str;
/// The left mouse button.
pub const MOUSE_LEFT: Binding = "Mouse0";
/// The middle mouse button.
pub const MOUSE_MIDDLE: Binding = "Mouse1";
/// The right mouse button.
pub const MOUSE_RIGHT: Binding = "Mouse2";
/// One step of the mouse wheel away from the player.
pub const WHEEL_UP: Binding = "WheelUp";
/// One step of the mouse wheel to the player.
pub const WHEEL_DOWN: Binding = "WheelDown";

impl Action {
    /// All actions.
    pub const ALL: [Action; 29] = [
        Action::MoveForward,
        Action::MoveBack,
        Action::MoveLeft,
        Action::MoveRight,
        Action::MoveUp,
        Action::MoveDown,
        Action::Primary,
        Action::Secondary,
        Action::ToolTerrain,
        Action::ToolBrick,
        Action::ToolPaint,
        Action::ToolDelete,
        Action::PickBrick,
        Action::PickColor,
        Action::RotateLeft,
        Action::RotateRight,
        Action::TiltForward,
        Action::TiltBack,
        Action::SnapNearer,
        Action::SnapFarther,
        Action::SnapAuto,
        Action::BoxHeight,
        Action::Studio,
        Action::Confirm,
        Action::Remote,
        Action::Park,
        Action::RemoveObject,
        Action::Home,
        Action::Cancel,
    ];

    /// The keys of the action. The player cannot change them (G-25).
    /// Shift has two actions. The context selects the effect.
    pub const fn bindings(self) -> &'static [Binding] {
        match self {
            Action::MoveForward => &["KeyW"],
            Action::MoveBack => &["KeyS"],
            Action::MoveLeft => &["KeyA"],
            Action::MoveRight => &["KeyD"],
            Action::MoveUp => &["Space"],
            Action::MoveDown | Action::BoxHeight => &["ShiftLeft", "ShiftRight"],
            Action::Primary => &[MOUSE_LEFT],
            Action::Secondary => &[MOUSE_RIGHT],
            Action::ToolTerrain => &["KeyT"],
            Action::ToolBrick => &["KeyF"],
            Action::ToolPaint => &["KeyP"],
            Action::ToolDelete => &["KeyR"],
            Action::PickBrick => &["KeyX"],
            Action::PickColor => &["KeyC"],
            Action::RotateLeft => &["KeyQ", "ArrowLeft"],
            Action::RotateRight => &["KeyE", "ArrowRight"],
            Action::TiltForward => &["ArrowUp"],
            Action::TiltBack => &["ArrowDown"],
            Action::SnapNearer => &["BracketLeft", WHEEL_DOWN],
            Action::SnapFarther => &["BracketRight", WHEEL_UP],
            Action::SnapAuto => &["Digit0", MOUSE_MIDDLE],
            Action::Studio => &["KeyO"],
            Action::Confirm => &["Enter"],
            Action::Remote => &["KeyJ"],
            Action::Park => &["KeyG"],
            Action::RemoveObject => &["Delete", "Backspace"],
            Action::Home => &["KeyH"],
            Action::Cancel => &["Escape"],
        }
    }

    /// All actions of a key, mouse button or wheel direction.
    pub fn of_binding(binding: &str) -> impl Iterator<Item = Action> + '_ {
        Self::ALL.into_iter().filter(move |action| action.bindings().contains(&binding))
    }
}

/// If a key went down or up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionPhase {
    /// Down. A wheel step sends only this.
    Press,
    /// Up.
    Release,
}

/// Where an action came from. SNP-10: a wheel step is 0.5 studs, a key step 0.25.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionSource {
    /// A key.
    Key,
    /// A mouse button.
    Mouse,
    /// The mouse wheel.
    Wheel,
}

/// One change of an action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActionEvent {
    /// The action.
    pub action: Action,
    /// Down or up.
    pub phase: ActionPhase,
    /// Key, mouse button or wheel.
    pub source: ActionSource,
}

/// The input of one frame. The input source fills it at the start of the frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InputState {
    /// The action changes of this frame, in the order in which they came.
    pub events: Vec<ActionEvent>,
    /// The number of keys and buttons of each action that are down.
    held: [u8; Action::ALL.len()],
    /// G-23: true after two quick pushes of the forward key, while it is held.
    pub fast: bool,
    /// The mouse movement of this frame in CSS pixels: positive x is to the right and
    /// positive y is down. It is 0 while the mouse is not captured.
    pub look: (f64, f64),
}

impl InputState {
    /// True while a key or button of the action is down. An action with two keys
    /// stays held until the two are up.
    pub fn held(&self, action: Action) -> bool {
        self.held[action as usize] > 0
    }

    /// True if the action went down in this frame.
    pub fn pressed(&self, action: Action) -> bool {
        self.events.iter().any(|e| e.action == action && e.phase == ActionPhase::Press)
    }

    /// Adds an event and updates `held`. For the input source and for tests.
    ///
    /// The input source sends one press when a key goes down and one release when it
    /// goes up. It does not send the repeated presses that the browser makes while a
    /// key stays down.
    pub fn push(&mut self, event: ActionEvent) {
        if event.source != ActionSource::Wheel {
            let count = &mut self.held[event.action as usize];
            *count = match event.phase {
                ActionPhase::Press => count.saturating_add(1),
                ActionPhase::Release => count.saturating_sub(1),
            };
        }
        self.events.push(event);
    }

    /// CAM-06: adds a release for each action that is held, and no action is held
    /// after it. The input source calls it when the page loses the focus or the
    /// browser frees the mouse.
    pub fn release_all(&mut self) {
        for action in Action::ALL {
            if std::mem::take(&mut self.held[action as usize]) > 0 {
                let (phase, source) = (ActionPhase::Release, ActionSource::Key);
                self.events.push(ActionEvent { action, phase, source });
            }
        }
        self.fast = false;
    }

    /// Adds a key press. For tests.
    pub fn press(&mut self, action: Action) {
        self.push(ActionEvent { action, phase: ActionPhase::Press, source: ActionSource::Key });
    }

    /// Adds a key release. For tests.
    pub fn release(&mut self, action: Action) {
        self.push(ActionEvent { action, phase: ActionPhase::Release, source: ActionSource::Key });
    }

    /// Removes the events and the mouse movement. The game loop calls it at the end
    /// of each frame. Held actions stay held.
    pub fn end_frame(&mut self) {
        self.events.clear();
        self.look = (0.0, 0.0);
    }
}

/// G-09, G-26: the player holds a key or a button for [`HOLD_TO_CONFIRM_SECONDS`] to
/// confirm an action that removes much work.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hold {
    seconds: f64,
}

impl Hold {
    /// Each frame. True one time, when the player held it long enough. After that, the
    /// player must let go before it starts again.
    pub fn update(&mut self, held: bool, dt: f64) -> bool {
        let before = self.seconds;
        self.seconds = if held { before + dt } else { 0.0 };
        before < HOLD_TO_CONFIRM_SECONDS && self.seconds >= HOLD_TO_CONFIRM_SECONDS
    }

    /// 0 to 1, for the display.
    pub fn progress(&self) -> f64 {
        (self.seconds / HOLD_TO_CONFIRM_SECONDS).min(1.0)
    }
}

/// Reads the keyboard and the mouse of the browser.
pub trait InputSource {
    /// Moves what came since the last call into `input`, and sets `pointer_locked`
    /// in the game state. The game loop calls it at the start of each frame.
    fn poll(&mut self, state: &mut GameState, input: &mut InputState);
    /// G-15: asks the browser to capture the mouse. The browser can refuse:
    /// `pointer_locked` in the game state says what happened.
    fn capture_pointer(&mut self);
    /// Frees the mouse, for example for a picker.
    fn release_pointer(&mut self);
    /// UI-06, B-08: the text on the key of this action for the keyboard of the player.
    fn key_label(&self, action: Action) -> String;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn each_action_has_a_key_and_its_own_number() {
        for (i, action) in Action::ALL.into_iter().enumerate() {
            assert_eq!(action as usize, i);
            assert!(!action.bindings().is_empty());
        }
    }

    #[test]
    fn b_03_never_uses_ctrl_alt_meta_or_a_browser_key() {
        for action in Action::ALL {
            for binding in action.bindings() {
                let bad = ["Control", "Alt", "Meta", "OS", "Tab", "F1"];
                assert!(!bad.iter().any(|b| binding.starts_with(b)), "{binding}");
            }
        }
    }

    #[test]
    fn shares_a_key_only_where_the_context_selects_the_action() {
        let mut by_key: BTreeMap<&str, Vec<Action>> = BTreeMap::new();
        for action in Action::ALL {
            for binding in action.bindings() {
                by_key.entry(binding).or_default().push(action);
            }
        }
        let shared: Vec<_> = by_key.into_iter().filter(|(_, a)| a.len() > 1).collect();
        // Shift flies down, and during a terrain drag it sets the box height (TER-08).
        let both = vec![Action::MoveDown, Action::BoxHeight];
        assert_eq!(shared, [("ShiftLeft", both.clone()), ("ShiftRight", both)]);
        assert_eq!(Action::of_binding("KeyW").collect::<Vec<_>>(), [Action::MoveForward]);
    }

    #[test]
    fn keeps_held_actions_across_frames() {
        let mut input = InputState::default();
        input.press(Action::MoveForward);
        assert!(input.held(Action::MoveForward) && input.pressed(Action::MoveForward));
        input.end_frame();
        assert!(input.held(Action::MoveForward) && !input.pressed(Action::MoveForward));
        input.release(Action::MoveForward);
        assert!(!input.held(Action::MoveForward));
    }

    #[test]
    fn an_action_with_two_keys_stays_held_until_the_two_are_up() {
        let mut input = InputState::default();
        // Shift left, then Shift right, then Shift right goes up.
        input.press(Action::MoveDown);
        input.press(Action::MoveDown);
        input.release(Action::MoveDown);
        assert!(input.held(Action::MoveDown));
        input.release(Action::MoveDown);
        assert!(!input.held(Action::MoveDown));
        // One release too many does no harm.
        input.release(Action::MoveDown);
        input.press(Action::MoveDown);
        assert!(input.held(Action::MoveDown));
    }

    #[test]
    fn cam_06_releases_all_held_actions_when_the_page_loses_the_focus() {
        let mut input = InputState::default();
        input.press(Action::MoveForward);
        input.press(Action::MoveDown);
        input.press(Action::MoveDown);
        input.fast = true;
        input.end_frame();
        input.release_all();
        assert!(!input.held(Action::MoveForward) && !input.held(Action::MoveDown) && !input.fast);
        let released: Vec<Action> = input.events.iter().map(|event| event.action).collect();
        assert_eq!(released, [Action::MoveForward, Action::MoveDown]);
        assert!(input.events.iter().all(|event| event.phase == ActionPhase::Release));
    }

    #[test]
    fn g_26_a_hold_confirms_one_time_after_one_second() {
        let mut hold = Hold::default();
        assert!(!hold.update(true, 0.75));
        assert_eq!(hold.progress(), 0.75);
        assert!(!hold.update(false, 0.75), "the player let go");
        assert!(!hold.update(true, 0.75));
        assert!(hold.update(true, 0.25));
        assert!(!hold.update(true, 5.0), "only one time");
        assert_eq!(hold.progress(), 1.0);
    }
}
