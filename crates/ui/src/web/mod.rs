//! The browser part: makes the HTML of the UI and keeps it current.

mod crosshair;
mod dom;
mod panel;
mod pickers;

use crate::command::Command;
use crate::flow::{MouseFlow, MouseOrder};
use brick_core::ui::{UI_ROOT_ID, UiFrame, UiHost, UiSlot};
use crosshair::Crosshair;
use dom::{Text, document, element, set_shown};
use panel::Panel;
use pickers::Pickers;
use std::cell::RefCell;
use std::rc::Rc;
use web_sys::Element;

/// The clicks since the last frame.
type Commands = Rc<RefCell<Vec<Command>>>;

pub struct WebUi {
    commands: Commands,
    flow: MouseFlow,
    crosshair: Crosshair,
    panel: Panel,
    pickers: Pickers,
    /// The containers of the slots left, right, center and full.
    slots: [Element; 4],
    prompt: Element,
    prompt_text: Text,
    /// A prompt of a different module. It replaces the one of the UI.
    foreign_prompt: Option<String>,
}

impl WebUi {
    /// Makes the HTML. It panics if the page has no element for the UI: `brickgame`
    /// shows the text then.
    pub fn new() -> Self {
        let root = document().get_element_by_id(UI_ROOT_ID).expect("the element of the UI");
        let style = element("style", "", &root);
        style.set_text_content(Some(include_str!("../style.css")));
        let commands = Commands::default();
        // The order of the elements is the order of the layers, from the bottom up.
        let crosshair = Crosshair::new(&root);
        let prompt = element("div", "ui-prompt", &root);
        set_shown(&prompt, false);
        let left = element("div", "ui-slots ui-slots-left", &root);
        let panel = Panel::new(&left, commands.clone());
        let right = element("div", "ui-slots ui-slots-right", &root);
        let center = element("div", "ui-slots ui-slots-center", &root);
        let pickers = Pickers::new(&root, commands.clone());
        let full = element("div", "ui-slots ui-slots-full", &root);
        Self {
            commands,
            flow: MouseFlow::default(),
            crosshair,
            panel,
            pickers,
            slots: [left, right, center, full],
            prompt_text: Text::new(prompt.clone()),
            prompt,
            foreign_prompt: None,
        }
    }
}

impl UiHost for WebUi {
    fn mount(&mut self, name: &str, slot: UiSlot) -> String {
        let container = match slot {
            UiSlot::Left => &self.slots[0],
            UiSlot::Right => &self.slots[1],
            UiSlot::Center => &self.slots[2],
            UiSlot::Full => &self.slots[3],
        };
        let id = format!("ui-{name}");
        element("div", "ui-slot", container).set_id(&id);
        id
    }

    fn set_prompt(&mut self, text: Option<&str>) {
        self.foreign_prompt = text.map(str::to_string);
    }

    fn update(&mut self, frame: &mut UiFrame) {
        let commands = std::mem::take(&mut *self.commands.borrow_mut());
        for command in commands {
            command.run(frame);
        }
        self.pickers.update(frame);
        match self.flow.update(frame.state.picker.is_some(), frame.state.pointer_locked, frame.dt) {
            Some(MouseOrder::Free) => frame.input.release_pointer(),
            Some(MouseOrder::Capture) => frame.input.capture_pointer(),
            None => {}
        }
        let prompt = self.foreign_prompt.as_deref().or(self.flow.prompt());
        if self.prompt_text.set(prompt.unwrap_or_default()) {
            set_shown(&self.prompt, prompt.is_some());
        }
        self.crosshair.update(frame.state, frame.tool_status);
        self.panel.update(frame);
    }
}
