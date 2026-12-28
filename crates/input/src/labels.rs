//! B-08: the text on each key for the keyboard of the player.
//!
//! The game uses the position of a key. Its letter comes from the browser: Chrome and
//! Edge give the full layout. In the other browsers, the game learns the letter of a
//! key when the player pushes it. Until then, the letter is that of a US keyboard.

use brick_core::input::{Action, MOUSE_LEFT, MOUSE_MIDDLE, MOUSE_RIGHT, WHEEL_DOWN, WHEEL_UP};
use std::collections::HashMap;

/// The known letters of the keyboard of the player.
#[derive(Default)]
pub struct Labels {
    letters: HashMap<String, String>,
}

/// The keys that have a letter or a sign, which a keyboard layout can move.
fn is_writing_key(code: &str) -> bool {
    ["Key", "Digit", "Bracket"].iter().any(|start| code.starts_with(start))
}

impl Labels {
    /// The browser says that the key at the position `code` writes `text`.
    pub fn learn(&mut self, code: &str, text: &str) {
        let mut chars = text.chars();
        let (Some(letter), None) = (chars.next(), chars.next()) else { return };
        if !is_writing_key(code) || letter.is_whitespace() || letter.is_control() {
            return;
        }
        // Some letters have a large form with two letters. They stay small.
        let large: String = letter.to_uppercase().collect();
        let label = if large.chars().count() == 1 { large } else { letter.to_string() };
        self.letters.insert(code.to_string(), label);
    }

    /// The text on the first key of the action.
    pub fn of_action(&self, action: Action) -> String {
        self.of_binding(action.bindings()[0])
    }

    fn of_binding(&self, binding: &str) -> String {
        if let Some(letter) = self.letters.get(binding) {
            return letter.clone();
        }
        match binding {
            MOUSE_LEFT => "Left click",
            MOUSE_MIDDLE => "Middle click",
            MOUSE_RIGHT => "Right click",
            WHEEL_UP => "Wheel up",
            WHEEL_DOWN => "Wheel down",
            "ShiftLeft" | "ShiftRight" => "Shift",
            "BracketLeft" => "[",
            "BracketRight" => "]",
            "ArrowUp" => "↑",
            "ArrowDown" => "↓",
            "ArrowLeft" => "←",
            "ArrowRight" => "→",
            "Escape" => "Esc",
            code => code.trim_start_matches("Key").trim_start_matches("Digit"),
        }
        .to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn b_08_shows_the_letters_of_a_german_keyboard() {
        let mut labels = Labels::default();
        assert_eq!(labels.of_action(Action::SnapNearer), "[");
        for (code, text) in [("BracketLeft", "ü"), ("BracketRight", "+"), ("KeyW", "w")] {
            labels.learn(code, text);
        }
        assert_eq!(labels.of_action(Action::SnapNearer), "Ü");
        assert_eq!(labels.of_action(Action::SnapFarther), "+");
        assert_eq!(labels.of_action(Action::MoveForward), "W");
    }

    #[test]
    fn b_08_ignores_texts_that_are_not_one_letter() {
        let mut labels = Labels::default();
        for (code, text) in [("KeyQ", "Dead"), ("KeyQ", ""), ("KeyQ", " "), ("Space", "x")] {
            labels.learn(code, text);
        }
        labels.learn("KeyX", "ß");
        assert_eq!(labels.of_action(Action::RotateLeft), "Q");
        assert_eq!(labels.of_action(Action::MoveUp), "Space");
        assert_eq!(labels.of_action(Action::PickBrick), "ß");
    }

    #[test]
    fn ui_06_each_action_has_a_label_that_a_player_understands() {
        let labels = Labels::default();
        for action in Action::ALL {
            let label = labels.of_action(action);
            let code = ["Key", "Digit", "Mouse", "Arrow", "Bracket"];
            assert!(!label.is_empty() && !code.iter().any(|c| label.starts_with(c)), "{label}");
        }
        assert_eq!(labels.of_action(Action::SnapAuto), "0");
        assert_eq!(labels.of_action(Action::MoveDown), "Shift");
    }
}
