//! The HTML of the studio panel (OBJ-04, C-11).

mod dom;

use crate::flow::{Clicks, Command, can_change};
use crate::model::{self, Data};
use brick_core::game::Game;
use brick_core::input::Action;
use brick_core::state::{PickerId, Place};
use brick_core::ui::{UiHost, UiSlot};
use dom::{button, document, element, listen, row, set_shown, set_text};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlButtonElement, HtmlInputElement, KeyboardEvent, MouseEvent};

type SharedClicks = Rc<RefCell<Clicks>>;

/// The parts of the panel that change.
pub struct Panel {
    clicks: SharedClicks,
    root: Element,
    bricks: Element,
    color: Element,
    held: Element,
    held_name: Element,
    held_lines: Vec<Element>,
    remove: HtmlInputElement,
    turn: HtmlButtonElement,
    spawn: HtmlButtonElement,
    discard: HtmlButtonElement,
    /// The elements that show the key of an action.
    keys: Vec<(Element, Action)>,
    help: Element,
    /// What the page shows. `None` while the panel is hidden.
    shown: Option<Shown>,
}

#[derive(Clone, PartialEq)]
struct Shown {
    data: Data,
    can_change: bool,
    /// In percent.
    discard: u32,
}

/// Counts as "held" from the push of the button until the player lets go or leaves it.
fn listen_hold(button: &Element, clicks: &SharedClicks) {
    let start = clicks.clone();
    listen(button, "pointerdown", move |event| {
        // The menu of the right button takes the event of the release.
        let main = event.dyn_into::<MouseEvent>().is_ok_and(|event| event.button() == 0);
        start.borrow_mut().discard = main;
    });
    for name in ["pointerup", "pointerleave", "pointercancel", "contextmenu", "keyup", "blur"] {
        let clicks = clicks.clone();
        listen(button, name, move |_| clicks.borrow_mut().discard = false);
    }
    let clicks = clicks.clone();
    listen(button, "keydown", move |event| {
        let key = event.dyn_into::<KeyboardEvent>().map(|event| event.code());
        if key.is_ok_and(|key| key == "Enter" || key == "Space") {
            clicks.borrow_mut().discard = true;
        }
    });
}

impl Panel {
    /// Makes the panel. It is hidden until the player goes into the studio.
    pub fn new(ui: &mut dyn UiHost) -> Self {
        let id = ui.mount("studio", UiSlot::Left);
        let slot = document().get_element_by_id(&id).expect("the container of the UI");
        let style = element("style", "", "", &slot);
        set_text(&style, include_str!("../style.css"));
        let root = element("section", "ui-panel", "", &slot);
        set_shown(&root, false);
        let clicks = SharedClicks::default();
        let mut keys = Vec::new();

        element("h1", "ui-title", "Object studio", &root);
        let bricks = row("Bricks", &root);
        let color = row("Color", &root);
        let held = element("div", "", "", &root);
        let held_name = element("h2", "ui-heading", "", &held);
        let held_lines = model::HELD.map(|name| row(name, &held)).into();

        element("h2", "ui-heading", "Build", &root);
        let mut add = |name: &str, class: &str, action: Option<Action>, parent: &Element| {
            let button = button(name, class, parent);
            if let Some(action) = action {
                keys.push((element("kbd", "ui-key", "", &button), action));
            }
            button
        };
        let on_click = |button: &Element, command: Command| {
            let clicks = clicks.clone();
            listen(button, "click", move |_| clicks.borrow_mut().commands.push(command));
        };
        let pick = element("div", "ui-buttons", "", &root);
        let button = add("Brick", "", Some(Action::PickBrick), &pick);
        on_click(&button, Command::Pick(PickerId::Brick));
        let button = add("Color", "", Some(Action::PickColor), &pick);
        on_click(&button, Command::Pick(PickerId::Color));
        let label = element("label", "ui-setting studio-remove", "", &root);
        element("span", "", "Remove bricks", &label);
        let remove: HtmlInputElement = element("input", "", "", &label).unchecked_into();
        remove.set_type("checkbox");
        let (list, switch) = (clicks.clone(), remove.clone());
        listen(&remove, "change", move |_| {
            list.borrow_mut().commands.push(Command::Remove(switch.checked()));
        });
        let edit = element("div", "ui-buttons", "", &root);
        let turn = add("Turn front arrow", "", None, &edit);
        on_click(&turn, Command::TurnFront);
        let discard = add("Hold to discard", "studio-discard", None, &edit);
        listen_hold(&discard, &clicks);
        let finish = element("div", "ui-buttons", "", &root);
        let spawn = add("Spawn object", "ui-button-main", Some(Action::Confirm), &finish);
        on_click(&spawn, Command::Spawn);
        let leave = add("Back to world", "", Some(Action::Studio), &finish);
        on_click(&leave, Command::Leave);
        element("p", "ui-note", "The build stays here when you leave.", &root);
        let help = element("div", "", "", &root);
        Self {
            clicks,
            root,
            bricks,
            color,
            held,
            held_name,
            held_lines,
            remove,
            turn,
            spawn,
            discard,
            keys,
            help,
            shown: None,
        }
    }

    /// The clicks since the last frame.
    pub fn clicks(&mut self) -> Clicks {
        let mut clicks = self.clicks.borrow_mut();
        Clicks { commands: std::mem::take(&mut clicks.commands), discard: clicks.discard }
    }

    /// Shows the panel in the studio, and changes the page only if the data changed.
    pub fn update(&mut self, game: &Game, discard_progress: f64) {
        // A picker fills the screen.
        let visible = game.state.place == Place::Studio && game.state.picker.is_none();
        let shown = visible.then(|| Shown {
            data: model::data(game),
            can_change: can_change(game),
            discard: (discard_progress * 100.0) as u32,
        });
        if shown == self.shown {
            return;
        }
        if shown.is_some() != self.shown.is_some() {
            set_shown(&self.root, visible);
            // A hidden button gets no event when the player lets go.
            self.clicks.borrow_mut().discard = false;
        }
        if let Some(new) = &shown {
            self.show(game, new);
        }
        self.shown = shown;
    }

    fn show(&self, game: &Game, new: &Shown) {
        let label = |action| game.input_source.key_label(action);
        let data = &new.data;
        set_text(&self.bricks, &data.bricks.to_string());
        set_text(&self.color, data.color);
        self.remove.set_checked(data.remove);
        set_shown(&self.held, data.held.is_some());
        if let Some((name, lines)) = &data.held {
            set_text(&self.held_name, name);
            for (element, text) in self.held_lines.iter().zip(lines) {
                set_text(element, text);
            }
        }
        let has_build = new.can_change && data.bricks > 0;
        self.turn.set_disabled(!new.can_change);
        self.spawn.set_disabled(!has_build);
        self.discard.set_disabled(!has_build);
        if !has_build {
            // A disabled button gets no event when the player lets go.
            self.clicks.borrow_mut().discard = false;
        }
        let _ = self.discard.set_attribute("style", &format!("--studio-hold: {}%", new.discard));

        // The browser tells the letters of the keyboard after the start (B-08), so the
        // help is made again each time the panel opens.
        let before = self.shown.as_ref().map(|shown| shown.data.remove);
        if before != Some(data.remove) {
            for (key, action) in &self.keys {
                set_text(key, &label(*action));
            }
            set_text(&self.help, "");
            element("h2", "ui-heading", "Keys", &self.help);
            for (text, actions) in model::help(data.remove) {
                let keys = row(text, &self.help);
                for action in actions {
                    element("kbd", "ui-key", &label(action), &keys);
                    let _ = keys.append_with_str_1(" ");
                }
            }
        }
    }
}
