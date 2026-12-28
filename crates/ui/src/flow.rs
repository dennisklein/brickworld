//! Who has the mouse: the game, or the pickers and the panel (UI-08, G-15, B-04).

/// The browser needs a moment to give the mouse. The prompt waits for it.
const PROMPT_DELAY_SECONDS: f64 = 0.4;

/// What the UI tells the input source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseOrder {
    /// A picker opened: the player needs the mouse pointer.
    Free,
    /// A picker closed: the game wants the mouse again.
    Capture,
}

/// Follows the pickers and the mouse from frame to frame.
#[derive(Default)]
pub struct MouseFlow {
    picker_open: bool,
    was_captured: bool,
    /// How long the mouse is free with no open picker.
    free_seconds: f64,
}

impl MouseFlow {
    /// Each frame. UI-08: a picker frees the mouse. G-15: its end captures it again.
    pub fn update(&mut self, picker_open: bool, captured: bool, dt: f64) -> Option<MouseOrder> {
        self.was_captured |= captured;
        self.free_seconds = if captured || picker_open { 0.0 } else { self.free_seconds + dt };
        let before = std::mem::replace(&mut self.picker_open, picker_open);
        match (before, picker_open) {
            (false, true) => Some(MouseOrder::Free),
            (true, false) => Some(MouseOrder::Capture),
            _ => None,
        }
    }

    /// G-15, B-04: the text at the screen center while the mouse is free.
    pub fn prompt(&self) -> Option<&'static str> {
        (self.free_seconds >= PROMPT_DELAY_SECONDS).then_some(if self.was_captured {
            "Click to continue"
        } else {
            "Click to play"
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn g_15_captures_the_mouse_again_when_the_picker_closes() {
        let mut flow = MouseFlow::default();
        assert_eq!(flow.update(false, true, 0.1), None);
        assert_eq!(flow.update(true, true, 0.1), Some(MouseOrder::Free));
        assert_eq!(flow.update(true, false, 9.0), None);
        assert_eq!(flow.prompt(), None, "a picker is open");
        assert_eq!(flow.update(false, false, 0.1), Some(MouseOrder::Capture));
        assert_eq!(flow.prompt(), None, "the browser has time to answer");
        assert_eq!(flow.update(false, true, 0.1), None);
        assert_eq!(flow.prompt(), None);
    }

    #[test]
    fn b_04_shows_click_to_continue_when_the_mouse_stays_free() {
        let mut flow = MouseFlow::default();
        flow.update(false, false, 0.5);
        assert_eq!(flow.prompt(), Some("Click to play"));
        flow.update(false, true, 0.1);
        assert_eq!(flow.prompt(), None);
        flow.update(false, false, 0.5);
        assert_eq!(flow.prompt(), Some("Click to continue"));
    }
}
