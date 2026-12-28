//! The brick picker (CAT-05, G-18) and the color picker (COL-03).

use super::Commands;
use super::dom::{element, event_attribute, listen, set_attribute, set_shown, text_element};
use crate::command::Command;
use brick_core::colors::ColorId;
use brick_core::input::Action;
use brick_core::pack::{BrickPack, PartIndex};
use brick_core::state::{GameState, PickerId};
use brick_core::ui::UiFrame;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement};

/// The width and height of a brick image on the screen, in CSS pixels (`style.css`).
const IMAGE_PIXELS: f64 = 80.0;

pub struct Pickers {
    screen: Element,
    open: Option<PickerId>,
}

impl Pickers {
    pub fn new(root: &Element, commands: Commands) -> Self {
        let screen = element("div", "ui-screen ui-picker", root);
        set_shown(&screen, false);
        listen(&screen, "click", move |event| {
            let number = |name| event_attribute(&event, name).and_then(|v| v.parse::<u16>().ok());
            let color = |index: u16| u8::try_from(index).ok().and_then(ColorId::new);
            if let Some(part) = number("data-part") {
                commands.borrow_mut().push(Command::ChoosePart(PartIndex(part)));
            } else if let Some(color) = number("data-color").and_then(color) {
                commands.borrow_mut().push(Command::ChooseColor(color));
            }
        });
        Self { screen, open: None }
    }

    /// Makes the content when a picker opens, and removes it when the picker closes.
    pub fn update(&mut self, frame: &UiFrame) {
        if self.open == frame.state.picker {
            return;
        }
        self.open = frame.state.picker;
        self.screen.set_text_content(None);
        set_shown(&self.screen, self.open.is_some());
        let Some(picker) = self.open else { return };
        let (title, action) = match picker {
            PickerId::Brick => ("Bricks", Action::PickBrick),
            PickerId::Color => ("Colors", Action::PickColor),
        };
        let head = element("div", "ui-picker-head", &self.screen);
        text_element("h1", "ui-title", title, &head);
        let hint = element("span", "ui-note", &head);
        text_element("kbd", "ui-key", &frame.input.key_label(action), &hint);
        text_element("span", "", " closes", &hint);
        match picker {
            PickerId::Brick => self.show_bricks(frame.state, frame.pack),
            PickerId::Color => self.show_colors(frame.state),
        }
        // The keyboard starts at the selected item. The first one is in the top row, so
        // the picker does not scroll away from the last used bricks.
        let selected = self.screen.query_selector("[aria-pressed=true]").ok().flatten();
        if let Some(selected) = selected.and_then(|item| item.dyn_into::<HtmlElement>().ok()) {
            let _ = selected.focus();
        }
    }

    fn show_bricks(&self, state: &GameState, pack: &BrickPack) {
        if !state.recent_parts.is_empty() {
            text_element("h2", "ui-heading", "Last used", &self.screen);
            let recent = element("div", "ui-bricks", &self.screen);
            for part in &state.recent_parts {
                brick(*part, pack, state.part == Some(*part), &recent);
            }
            text_element("h2", "ui-heading", "All bricks", &self.screen);
        }
        let grid = element("div", "ui-bricks", &self.screen);
        for part in pack.parts() {
            brick(part, pack, state.part == Some(part), &grid);
        }
    }

    fn show_colors(&self, state: &GameState) {
        let grid = element("div", "ui-colors", &self.screen);
        for color in ColorId::all() {
            let info = color.info();
            let item = item(info.name, state.color == color, "ui-color", &grid);
            set_attribute(&item, "data-color", &color.index().to_string());
            let [r, g, b] = info.rgb;
            // Half of the difference to opaque: the stripes show, and so does the color.
            let alpha = (1.0 + info.alpha) / 2.0;
            let style = format!("--ui-color: rgb({r} {g} {b} / {alpha})");
            set_attribute(&item, "style", &style);
        }
    }
}

/// A button of a grid. Its name shows on hover.
fn item(name: &str, selected: bool, class: &str, grid: &Element) -> Element {
    let item = element("button", class, grid);
    set_attribute(&item, "type", "button");
    set_attribute(&item, "aria-label", name);
    set_attribute(&item, "aria-pressed", if selected { "true" } else { "false" });
    set_attribute(&item, "data-name", name);
    item
}

fn brick(part: PartIndex, pack: &BrickPack, selected: bool, grid: &Element) {
    let Some(def) = pack.get(part) else { return };
    let item = item(&def.name, selected, "ui-brick", grid);
    set_attribute(&item, "data-part", &part.0.to_string());
    let image = element("span", "ui-brick-image", &item);
    if let (Some(url), Some(thumb)) = (&pack.thumbnails_url, def.thumbnail) {
        // All images are in one file. The inner element shows one of them.
        let inner = element("span", "", &image);
        let (size, scale) = (thumb.size, IMAGE_PIXELS / f64::from(thumb.size.max(1)));
        let style = format!(
            "width: {size}px; height: {size}px; transform: scale({scale}); \
             background: url(\"{url}\") -{}px -{}px",
            thumb.x, thumb.y
        );
        set_attribute(&inner, "style", &style);
    }
    text_element("span", "ui-brick-number", &def.id, &item);
}
