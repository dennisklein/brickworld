//! The rules between the events of the browser and the actions of the game.
//!
//! The [`Tracker`] collects what the browser sends between two frames. All times are
//! in seconds and come from the caller, so tests can run without a browser.

use brick_core::input::{
    Action, ActionEvent, ActionPhase, ActionSource, Binding, InputState, MOUSE_LEFT, MOUSE_MIDDLE,
    MOUSE_RIGHT, WHEEL_DOWN, WHEEL_UP,
};

/// G-23: two pushes of the forward key in this time start the fast flight.
const DOUBLE_PUSH_SECONDS: f64 = 0.35;
/// Some browsers send the key event of the Esc that freed the mouse, and some do not.
/// One key event that comes in this time after the loss of the mouse is the same push.
/// It is shorter than the time between two pushes of a player.
const SAME_ESC_SECONDS: f64 = 0.05;
/// Alt+Tab first takes the focus and then the mouse. The two together are one `Cancel`.
const SAME_CANCEL_SECONDS: f64 = 0.5;
/// After Esc, Chrome refuses to capture the mouse for about one second. A request from
/// a click is repeated until this time is over, so the player clicks only one time.
const RETRY_SECONDS: f64 = 2.0;
const RETRY_STEP_SECONDS: f64 = 0.25;
/// One step of a usual mouse wheel in CSS pixels. Browsers send 100 or 120.
const WHEEL_STEP_PIXELS: f64 = 100.0;
/// Below this value, the event is a part of a step: a touchpad and some wheels send
/// many small events, and the tracker adds them.
const WHEEL_SMALL_PIXELS: f64 = 50.0;
/// A mouse movement that is larger and faster than these is an error that some browsers
/// make when they move the hidden mouse back to the center. In a slow frame, one event
/// can have a large movement that is correct, so the size alone is not sufficient.
const LOOK_JUMP_PIXELS: f64 = 600.0;
const LOOK_JUMP_PIXELS_PER_SECOND: f64 = 20_000.0;

enum Change {
    Event(ActionEvent),
    Fast,
    ReleaseAll,
}

/// Which modifier keys are down with a key, except Shift.
#[derive(Clone, Copy, Default)]
pub struct Modifiers {
    /// Ctrl or Alt.
    pub ctrl_or_alt: bool,
    /// The Command or Windows key.
    pub meta: bool,
}

/// What a key event does with the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageEffect {
    /// The browser does its usual work.
    Keep,
    /// The event is only for the game (B-10).
    Prevent,
}

/// Collects the input between two frames.
#[derive(Default)]
pub struct Tracker {
    changes: Vec<Change>,
    /// The keys and buttons that are down and that the game knows.
    down: Vec<Binding>,
    look: (f64, f64),
    locked: bool,
    /// The game freed the mouse, so the loss of the capture is not an Esc.
    expects_release: bool,
    /// The game wants the mouse free. A capture that comes late must end.
    wants_free: bool,
    /// The browser freed the mouse at this time, and the key event did not come.
    esc_time: Option<f64>,
    /// The key event of Esc came while the mouse was captured.
    esc_key_first: bool,
    /// The loss of the focus sent a `Cancel` at this time.
    focus_cancel_time: Option<f64>,
    look_time: f64,
    forward_time: Option<f64>,
    wheel: f64,
    /// The time of the first request, and of the next one.
    retry: Option<(f64, f64)>,
}

fn key_binding(code: &str) -> Option<Binding> {
    let mut all = Action::ALL.into_iter().flat_map(|action| action.bindings());
    all.find(|binding| **binding == code).copied()
}

fn button_binding(button: i16) -> Option<Binding> {
    match button {
        0 => Some(MOUSE_LEFT),
        1 => Some(MOUSE_MIDDLE),
        2 => Some(MOUSE_RIGHT),
        _ => None,
    }
}

impl Tracker {
    /// True while the browser gives the mouse to the game.
    pub fn locked(&self) -> bool {
        self.locked
    }

    fn send(&mut self, binding: Binding, phase: ActionPhase, source: ActionSource) {
        let events =
            Action::of_binding(binding).map(|action| ActionEvent { action, phase, source });
        self.changes.extend(events.map(Change::Event));
    }

    fn press(&mut self, binding: Binding, source: ActionSource) {
        if !self.down.contains(&binding) {
            self.down.push(binding);
            self.send(binding, ActionPhase::Press, source);
        }
    }

    fn release(&mut self, binding: Binding, source: ActionSource) {
        if let Some(index) = self.down.iter().position(|b| *b == binding) {
            self.down.swap_remove(index);
            self.send(binding, ActionPhase::Release, source);
        }
    }

    fn cancel(&mut self) {
        for phase in [ActionPhase::Press, ActionPhase::Release] {
            self.send("Escape", phase, ActionSource::Key);
        }
    }

    /// CAM-06: the page lost the focus, or keys can go up without an event. A drag in
    /// progress is cancelled first, because its release would confirm it (TER-06).
    pub fn focus_lost(&mut self, now: f64) {
        let drag = [MOUSE_LEFT, MOUSE_RIGHT].iter().any(|button| self.down.contains(button));
        if self.locked && drag {
            self.focus_cancel_time = Some(now);
            self.cancel();
        }
        self.release_all();
    }

    fn release_all(&mut self) {
        self.down.clear();
        self.forward_time = None;
        self.changes.push(Change::ReleaseAll);
    }

    /// A key went down. `on_control`: a button, slider or checkbox of the page has the
    /// focus. It keeps the keys that it needs while the mouse is free.
    pub fn key_down(
        &mut self,
        code: &str,
        repeat: bool,
        modifiers: Modifiers,
        on_control: bool,
        now: f64,
    ) -> PageEffect {
        if code.starts_with("Meta") {
            // macOS does not send the release of a key while Command is down.
            self.focus_lost(now);
        }
        // B-03: the shortcuts of the browser and of the system stay as they are.
        if modifiers.ctrl_or_alt || modifiers.meta || code.starts_with("Meta") {
            return PageEffect::Keep;
        }
        if code == "Escape" {
            // B-04: while the mouse is captured, the loss of the capture is the Esc.
            if repeat {
                return PageEffect::Keep;
            }
            // The player wants the mouse to stay free.
            self.retry = None;
            let same = self.esc_time.take().is_some_and(|time| now - time < SAME_ESC_SECONDS);
            if self.locked {
                self.esc_key_first = true;
            } else if !same {
                self.cancel();
            }
            return PageEffect::Keep;
        }
        let for_control = matches!(code, "Space" | "Enter") || code.starts_with("Arrow");
        if on_control && for_control && !self.locked {
            return PageEffect::Keep;
        }
        let binding = key_binding(code);
        if let Some(binding) = binding.filter(|_| !repeat) {
            if Action::MoveForward.bindings().contains(&binding) && !self.down.contains(&binding) {
                let quick = |time: f64| now - time < DOUBLE_PUSH_SECONDS;
                if self.locked && self.forward_time.is_some_and(quick) {
                    self.changes.push(Change::Fast);
                }
                self.forward_time = Some(now);
            }
            self.press(binding, ActionSource::Key);
        }
        // F5, F11 and F12 stay with the browser.
        let function_key = code.starts_with('F') && code[1..].parse::<u8>().is_ok();
        if binding.is_some() || (self.locked && !function_key) {
            PageEffect::Prevent
        } else {
            PageEffect::Keep
        }
    }

    /// A key went up.
    pub fn key_up(&mut self, code: &str) {
        if code == "Escape" {
            (self.esc_time, self.esc_key_first) = (None, false);
        } else if code.starts_with("Meta") {
            self.release_all();
        } else if let Some(binding) = key_binding(code) {
            self.release(binding, ActionSource::Key);
        }
    }

    /// A mouse button went down on the canvas. True if the click must capture the
    /// mouse. CAM-05: such a click is not an action.
    pub fn button_down(&mut self, button: i16) -> bool {
        if !self.locked {
            return button == 0;
        }
        if let Some(binding) = button_binding(button) {
            self.press(binding, ActionSource::Mouse);
        }
        false
    }

    /// A mouse button went up.
    pub fn button_up(&mut self, button: i16) {
        if let Some(binding) = button_binding(button) {
            self.release(binding, ActionSource::Mouse);
        }
    }

    /// The mouse moved.
    pub fn mouse_move(&mut self, x: f64, y: f64, now: f64) {
        let seconds = now - std::mem::replace(&mut self.look_time, now);
        let size = x.abs().max(y.abs());
        let jump = size > LOOK_JUMP_PIXELS && size > seconds * LOOK_JUMP_PIXELS_PER_SECOND;
        if self.locked && !jump {
            self.look.0 += x;
            self.look.1 += y;
        }
    }

    /// The wheel turned. `pixels` is positive to the player. SNP-10: one step of the
    /// wheel is one action, and a touchpad gives an action after enough movement.
    pub fn wheel(&mut self, pixels: f64) {
        if !self.locked || !pixels.is_finite() || pixels == 0.0 {
            return;
        }
        let steps = if pixels.abs() >= WHEEL_SMALL_PIXELS {
            self.wheel = 0.0;
            (pixels.abs() / WHEEL_STEP_PIXELS).round().max(1.0) as u32
        } else {
            if self.wheel * pixels < 0.0 {
                self.wheel = 0.0;
            }
            self.wheel += pixels;
            let full = self.wheel.abs() >= WHEEL_STEP_PIXELS;
            if full {
                self.wheel -= WHEEL_STEP_PIXELS.copysign(pixels);
            }
            u32::from(full)
        };
        let binding = if pixels > 0.0 { WHEEL_DOWN } else { WHEEL_UP };
        for _ in 0..steps {
            self.send(binding, ActionPhase::Press, ActionSource::Wheel);
        }
    }

    /// The browser captured the mouse or freed it.
    pub fn lock_changed(&mut self, locked: bool, now: f64) {
        if locked == self.locked {
            return;
        }
        self.locked = locked;
        self.retry = None;
        self.wheel = 0.0;
        self.look_time = now;
        let key_first = std::mem::take(&mut self.esc_key_first);
        let sent = self.focus_cancel_time.take();
        if !locked {
            self.release_all();
            // C-10, B-04: Esc and Alt+Tab free the mouse and cancel.
            if !self.expects_release {
                self.esc_time = (!key_first).then_some(now);
                if !sent.is_some_and(|time| now - time < SAME_CANCEL_SECONDS) {
                    self.cancel();
                }
            }
        }
        self.expects_release = false;
    }

    /// The game asks the browser for the mouse now.
    pub fn capture_requested(&mut self, now: f64) {
        self.wants_free = false;
        if !self.locked {
            self.retry = Some((now, now + RETRY_STEP_SECONDS));
        }
    }

    /// The game frees the mouse now.
    pub fn release_requested(&mut self) {
        self.retry = None;
        self.wants_free = true;
        self.expects_release = self.locked;
    }

    /// Each frame: true if the browser gave the mouse after the game freed it. The game
    /// must free it again.
    pub fn must_release(&self) -> bool {
        self.locked && self.wants_free
    }

    /// Each frame: true if the browser did not give the mouse and the game must ask
    /// again.
    pub fn retry_capture(&mut self, now: f64) -> bool {
        let Some((first, next)) = self.retry else { return false };
        if now - first > RETRY_SECONDS {
            self.retry = None;
        } else if now >= next {
            self.retry = Some((first, now + RETRY_STEP_SECONDS));
            return true;
        }
        false
    }

    /// Moves all that came since the last call into the input of the frame.
    pub fn drain(&mut self, input: &mut InputState) {
        for change in self.changes.drain(..) {
            match change {
                Change::Event(event) => {
                    input.push(event);
                    if event.action == Action::MoveForward && event.phase == ActionPhase::Release {
                        input.fast = false;
                    }
                }
                Change::Fast => input.fast = true,
                Change::ReleaseAll => input.release_all(),
            }
        }
        let look = std::mem::take(&mut self.look);
        input.look = if self.locked { look } else { (0.0, 0.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Modifiers = Modifiers { ctrl_or_alt: false, meta: false };

    fn captured() -> Tracker {
        let mut tracker = Tracker::default();
        tracker.lock_changed(true, 0.0);
        tracker
    }

    fn down(tracker: &mut Tracker, code: &str, now: f64) -> PageEffect {
        tracker.key_down(code, false, NONE, false, now)
    }

    fn frame(tracker: &mut Tracker) -> InputState {
        let mut input = InputState::default();
        tracker.drain(&mut input);
        input
    }

    fn presses(input: &InputState) -> Vec<Action> {
        let press = |e: &&ActionEvent| e.phase == ActionPhase::Press;
        input.events.iter().filter(press).map(|e| e.action).collect()
    }

    #[test]
    fn cam_05_the_click_that_captures_the_mouse_is_not_an_action() {
        let mut tracker = Tracker::default();
        assert!(tracker.button_down(0));
        assert!(!tracker.button_down(2), "only the left button captures");
        tracker.lock_changed(true, 0.0);
        tracker.button_up(0);
        assert!(frame(&mut tracker).events.is_empty());
        assert!(!tracker.button_down(0));
        assert_eq!(presses(&frame(&mut tracker)), [Action::Primary]);
    }

    #[test]
    fn cam_06_a_loss_of_the_focus_releases_all_keys() {
        let mut tracker = captured();
        let mut input = InputState::default();
        down(&mut tracker, "KeyW", 1.0);
        down(&mut tracker, "KeyW", 1.1);
        tracker.drain(&mut input);
        assert!(input.held(Action::MoveForward));
        tracker.focus_lost(1.5);
        // The key goes up in a different window, and later the repeat of a key comes.
        tracker.key_up("KeyW");
        tracker.key_down("KeyW", true, NONE, false, 2.0);
        tracker.drain(&mut input);
        assert!(!input.held(Action::MoveForward));
        down(&mut tracker, "KeyW", 3.0);
        tracker.drain(&mut input);
        assert!(input.held(Action::MoveForward));
        tracker.key_up("KeyW");
        tracker.drain(&mut input);
        assert!(!input.held(Action::MoveForward));
    }

    #[test]
    fn b_04_one_esc_gives_one_cancel_in_each_browser() {
        let mut tracker = captured();
        // The key comes first, or later, or never. Then a quick second push comes.
        for (first, later) in [(true, false), (false, true), (false, false)] {
            tracker.lock_changed(true, 1.0);
            if first {
                down(&mut tracker, "Escape", 2.0);
            }
            tracker.lock_changed(false, 2.01);
            if later {
                down(&mut tracker, "Escape", 2.02);
            }
            assert_eq!(presses(&frame(&mut tracker)), [Action::Cancel]);
            down(&mut tracker, "Escape", 2.15);
            assert_eq!(presses(&frame(&mut tracker)), [Action::Cancel], "{first} {later}");
            tracker.key_up("Escape");
        }
    }

    #[test]
    fn ter_06_a_loss_of_the_focus_cancels_a_drag_before_the_button_goes_up() {
        let mut tracker = captured();
        tracker.button_down(2);
        frame(&mut tracker);
        tracker.focus_lost(1.0);
        let mut input = InputState::default();
        input.press(Action::Secondary);
        input.end_frame();
        tracker.drain(&mut input);
        let actions: Vec<_> = input.events.iter().map(|e| (e.action, e.phase)).collect();
        assert_eq!(actions[0], (Action::Cancel, ActionPhase::Press));
        assert_eq!(actions.last(), Some(&(Action::Secondary, ActionPhase::Release)));
        // Then the browser frees the mouse. It is the same Alt+Tab.
        tracker.lock_changed(false, 1.02);
        assert_eq!(presses(&frame(&mut tracker)), []);
        // The Command key during a drag.
        tracker.lock_changed(true, 5.0);
        tracker.button_down(0);
        frame(&mut tracker);
        down(&mut tracker, "MetaLeft", 6.0);
        assert_eq!(presses(&frame(&mut tracker)), [Action::Cancel]);
    }

    #[test]
    fn g_15_a_picker_that_frees_the_mouse_does_not_cancel() {
        let mut tracker = captured();
        down(&mut tracker, "KeyW", 0.9);
        frame(&mut tracker);
        tracker.release_requested();
        tracker.lock_changed(false, 1.0);
        assert_eq!(presses(&frame(&mut tracker)), []);
        // The next loss of the mouse is an Esc again.
        tracker.lock_changed(true, 2.0);
        tracker.lock_changed(false, 3.0);
        assert_eq!(presses(&frame(&mut tracker)), [Action::Cancel]);
    }

    #[test]
    fn g_15_asks_again_for_the_mouse_for_a_short_time() {
        let mut tracker = Tracker::default();
        tracker.capture_requested(1.0);
        assert!(!tracker.retry_capture(1.1));
        assert!(tracker.retry_capture(1.3));
        assert!(!tracker.retry_capture(1.31));
        assert!(!tracker.retry_capture(9.0));
        tracker.capture_requested(10.0);
        tracker.release_requested();
        assert!(!tracker.retry_capture(10.5));
        tracker.capture_requested(11.0);
        down(&mut tracker, "Escape", 11.1);
        assert!(!tracker.retry_capture(11.5), "Esc: the mouse stays free");
        tracker.capture_requested(12.0);
        tracker.lock_changed(true, 12.1);
        assert!(!tracker.retry_capture(12.5));
    }

    #[test]
    fn ui_08_a_late_capture_ends_when_a_picker_is_open() {
        let mut tracker = Tracker::default();
        tracker.capture_requested(1.0);
        tracker.release_requested();
        tracker.lock_changed(true, 1.1);
        assert!(tracker.must_release());
        tracker.release_requested();
        tracker.lock_changed(false, 1.2);
        assert_eq!(presses(&frame(&mut tracker)), []);
        tracker.capture_requested(2.0);
        tracker.lock_changed(true, 2.1);
        assert!(!tracker.must_release());
    }

    #[test]
    fn g_23_two_quick_pushes_of_w_are_fast_until_w_goes_up() {
        let mut tracker = captured();
        let mut input = InputState::default();
        let mut push = |tracker: &mut Tracker, time| {
            down(tracker, "KeyW", time);
            tracker.drain(&mut input);
            let fast = input.fast;
            tracker.key_up("KeyW");
            tracker.drain(&mut input);
            assert!(!input.fast);
            fast
        };
        assert!(!push(&mut tracker, 1.0));
        assert!(push(&mut tracker, 1.2));
        assert!(!push(&mut tracker, 2.0));
    }

    #[test]
    fn b_03_leaves_the_shortcuts_of_the_browser_alone() {
        let mut tracker = captured();
        for (ctrl_or_alt, meta) in [(true, false), (false, true)] {
            let with = Modifiers { ctrl_or_alt, meta };
            assert_eq!(tracker.key_down("KeyR", false, with, false, 1.0), PageEffect::Keep);
        }
        assert_eq!(presses(&frame(&mut tracker)), []);
        assert_eq!(down(&mut tracker, "F11", 1.0), PageEffect::Keep);
        // A key that has a modifier when it goes up is released.
        down(&mut tracker, "KeyW", 1.0);
        tracker.key_up("KeyW");
        assert!(!frame(&mut tracker).held(Action::MoveForward));
    }

    #[test]
    fn b_10_keys_in_the_game_do_not_scroll_or_search_the_page() {
        let mut tracker = captured();
        for code in ["Space", "ArrowUp", "Slash", "Tab"] {
            assert_eq!(down(&mut tracker, code, 1.0), PageEffect::Prevent);
        }
        let mut free = Tracker::default();
        assert_eq!(down(&mut free, "Tab", 1.0), PageEffect::Keep);
        assert_eq!(down(&mut free, "Space", 1.0), PageEffect::Prevent);
        frame(&mut free);
        // A slider of the panel keeps the arrow keys, and the picker key works there.
        assert_eq!(free.key_down("ArrowUp", false, NONE, true, 1.0), PageEffect::Keep);
        assert_eq!(free.key_down("KeyX", false, NONE, true, 1.0), PageEffect::Prevent);
        assert_eq!(presses(&frame(&mut free)), [Action::PickBrick]);
    }

    #[test]
    fn snp_10_one_step_of_the_wheel_is_one_action() {
        let steps = |tracker: &mut Tracker, pixels: &[f64]| {
            pixels.iter().for_each(|p| tracker.wheel(*p));
            presses(&frame(tracker))
        };
        let mut tracker = captured();
        for pixels in [-53.0, -100.0, -120.0] {
            assert_eq!(steps(&mut tracker, &[pixels]), [Action::SnapFarther]);
        }
        assert_eq!(steps(&mut tracker, &[200.0]), [Action::SnapNearer; 2]);
        // A touchpad sends many small events.
        assert_eq!(steps(&mut tracker, &[10.0; 9]), []);
        assert_eq!(steps(&mut tracker, &[10.0]), [Action::SnapNearer]);
        assert_eq!(steps(&mut tracker, &[-10.0; 4]), []);
        // A wheel that divides one step into parts.
        assert_eq!(steps(&mut captured(), &[15.0; 8]), [Action::SnapNearer]);
        assert_eq!(steps(&mut Tracker::default(), &[100.0]), []);
    }

    #[test]
    fn cam_03_the_mouse_turns_the_view_only_while_it_is_captured() {
        let mut tracker = Tracker::default();
        tracker.mouse_move(5.0, 5.0, 0.0);
        assert_eq!(frame(&mut tracker).look, (0.0, 0.0));
        tracker.lock_changed(true, 0.0);
        tracker.mouse_move(5.0, -2.0, 0.01);
        tracker.mouse_move(5.0, -2.0, 0.02);
        // An error of the browser.
        tracker.mouse_move(3000.0, 0.0, 0.03);
        assert_eq!(frame(&mut tracker).look, (10.0, -4.0));
        // A quick turn in a slow frame.
        tracker.mouse_move(700.0, 0.0, 0.13);
        assert_eq!(frame(&mut tracker).look, (700.0, 0.0));
        assert_eq!(frame(&mut tracker).look, (0.0, 0.0));
    }

    #[test]
    fn ter_08_shift_gives_the_two_actions_of_its_key() {
        let mut tracker = captured();
        down(&mut tracker, "ShiftLeft", 1.0);
        assert_eq!(presses(&frame(&mut tracker)), [Action::MoveDown, Action::BoxHeight]);
    }
}
