//! REM-02: the HTML of the box "Object Control".

use crate::help;
use brick_core::game::Game;
use brick_core::ui::{UiHost, UiSlot};
use web_sys::{Document, Element};

pub struct HelpBox {
    root: Element,
    /// The bar that fills while the player holds the key to remove the object.
    bar: Element,
    shown: bool,
    progress: f64,
}

fn document() -> Document {
    web_sys::window().and_then(|window| window.document()).expect("a document")
}

fn element(tag: &str, class: &str, text: &str, parent: &Element) -> Element {
    // The names are fixed texts of this file, so the browser accepts them.
    let element = document().create_element(tag).expect("a correct element name");
    element.set_class_name(class);
    if !text.is_empty() {
        element.set_text_content(Some(text));
    }
    parent.append_child(&element).expect("the parent takes elements");
    element
}

impl HelpBox {
    /// Makes the container. The box has content only during remote control.
    pub fn new(ui: &mut dyn UiHost) -> Self {
        let id = ui.mount("remote", UiSlot::Right);
        let root = document().get_element_by_id(&id).expect("the container of the UI");
        let bar = document().create_element("div").expect("a correct element name");
        Self { root, bar, shown: false, progress: 0.0 }
    }

    pub fn update(&mut self, game: &Game, progress: f64) {
        let shown = game.state.remote_object().is_some();
        if shown != self.shown {
            self.shown = shown;
            self.root.set_text_content(None);
            if shown {
                self.fill(game);
            }
        }
        if shown && progress != self.progress {
            self.progress = progress;
            let style = format!("height:4px;width:{:.0}%;background:#ff3b30", progress * 100.0);
            let _ = self.bar.set_attribute("style", &style);
        }
    }

    fn fill(&mut self, game: &Game) {
        let panel = element("section", "ui-panel", "", &self.root);
        element("h2", "ui-title", help::TITLE, &panel);
        for line in help::lines(|action| game.input_source.key_label(action)) {
            let row = element("div", "ui-row", "", &panel);
            element("span", "", line.text, &row);
            let keys = element("span", "", "", &row);
            for key in &line.keys {
                element("kbd", "ui-key", key, &keys);
                let _ = keys.append_with_str_1(" ");
            }
        }
        self.bar = element("div", "", "", &panel);
        self.progress = 0.0;
    }
}
