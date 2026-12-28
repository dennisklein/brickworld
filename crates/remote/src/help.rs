//! REM-02: the texts of the box "Object Control".

use brick_core::input::Action;

/// The title of the box.
pub const TITLE: &str = "Object Control";

/// One line: the effect, and the texts of its keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// What the keys do.
    pub text: &'static str,
    /// The texts on the keys.
    pub keys: Vec<String>,
}

/// The lines of the box. `label` gives the text on the key of an action (B-08).
pub fn lines(label: impl Fn(Action) -> String) -> Vec<Line> {
    use Action::*;
    let line = |text, actions: &[Action]| Line {
        text,
        keys: actions.iter().map(|action| label(*action)).collect(),
    };
    vec![
        Line { text: "Turn the nose", keys: vec!["Mouse".into()] },
        line("Fly forward, back", &[MoveForward, MoveBack]),
        line("Fly left, right", &[MoveLeft, MoveRight]),
        line("Fly up, down", &[MoveUp, MoveDown]),
        line("Push two times: fly fast", &[MoveForward, MoveForward]),
        line("Park: level, on the studs", &[Park]),
        line("Release the object", &[Remote]),
        line("Hold: remove the object", &[RemoveObject]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rem_02_the_box_shows_each_control() {
        let lines = lines(|action| action.bindings()[0].to_string());
        let keys: Vec<&str> =
            lines.iter().flat_map(|line| &line.keys).map(String::as_str).collect();
        for key in ["Mouse", "KeyW", "KeyS", "KeyA", "KeyD", "Space", "KeyG", "KeyJ", "Delete"] {
            assert!(keys.contains(&key), "{key}");
        }
    }
}
