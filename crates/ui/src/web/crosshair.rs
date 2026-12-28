//! The crosshair and the label below it (C-06, G-11, G-13).

use super::dom::{Text, element, set_attribute, set_shown};
use brick_core::colors::ColorId;
use brick_core::state::GameState;
use brick_core::tools::{CrosshairShape, ToolStatus};
use web_sys::Element;

/// The four shapes. Each one has a dark line below a light line, so it shows in front
/// of each color. The drop takes its color from the CSS variable `--ui-color`.
const SHAPES: &str = r#"<svg viewBox="-16 -16 32 32">
<g data-shape="plus"><path class="ui-line-dark" d="M-9 0H9M0-9V9"/><path class="ui-line" d="M-9 0H9M0-9V9"/></g>
<g data-shape="square"><path class="ui-line-dark" d="M-8-8H8V8H-8Z"/><path class="ui-line" d="M-8-8H8V8H-8Z"/><circle class="ui-dot" r="1.5"/></g>
<g data-shape="drop"><path class="ui-line-dark" d="M0-12C4-6 8-2 8 4A8 8 0 0 1-8 4C-8-2-4-6 0-12Z"/><path class="ui-drop" d="M0-12C4-6 8-2 8 4A8 8 0 0 1-8 4C-8-2-4-6 0-12Z"/></g>
<g data-shape="cross"><path class="ui-line-dark" d="M-8-8L8 8M8-8L-8 8"/><path class="ui-line ui-line-red" d="M-8-8L8 8M8-8L-8 8"/></g>
</svg>"#;

#[derive(Clone, Copy, PartialEq)]
struct Look {
    shape: Option<CrosshairShape>,
    color: ColorId,
    pale: bool,
    at_limit: bool,
}

pub struct Crosshair {
    cross: Element,
    label: Element,
    label_text: Text,
    look: Option<Look>,
}

impl Crosshair {
    pub fn new(root: &Element) -> Self {
        let cross = element("div", "ui-crosshair", root);
        cross.set_inner_html(SHAPES);
        let label = element("div", "ui-crosshair-label", root);
        set_shown(&cross, false);
        set_shown(&label, false);
        Self { cross, label_text: Text::new(label.clone()), label, look: None }
    }

    pub fn update(&mut self, state: &GameState, status: &ToolStatus) {
        let tool = state.active_tool().filter(|_| state.accepts_game_input());
        let look = Look {
            shape: tool.map(|tool| tool.crosshair()),
            color: state.color,
            pale: status.out_of_reach,
            at_limit: status.at_limit,
        };
        if self.look != Some(look) {
            self.look = Some(look);
            self.show(look);
        }
        let label = status.label.as_deref().filter(|_| tool.is_some()).unwrap_or_default();
        if self.label_text.set(label) {
            set_shown(&self.label, !label.is_empty());
        }
    }

    fn show(&self, look: Look) {
        set_shown(&self.cross, look.shape.is_some());
        let shape = match look.shape {
            Some(CrosshairShape::Plus) => "plus",
            Some(CrosshairShape::Square) => "square",
            Some(CrosshairShape::Drop) => "drop",
            Some(CrosshairShape::Cross) => "cross",
            None => "",
        };
        set_attribute(&self.cross, "data-shape", shape);
        let [r, g, b] = look.color.info().rgb;
        set_attribute(&self.cross, "style", &format!("--ui-color: rgb({r} {g} {b})"));
        let _ = self.cross.class_list().toggle_with_force("ui-pale", look.pale);
        let _ = self.label.class_list().toggle_with_force("ui-at-limit", look.at_limit);
    }
}
