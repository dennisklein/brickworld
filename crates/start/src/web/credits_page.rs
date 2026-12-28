//! The HTML of the credits page (G-25, B-02).

use super::dom::{button, element, set_attribute};
use crate::credits::{self, Link};
use brick_core::pack::PackCredit;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlDialogElement};

/// The credits page. The browser closes it with Esc.
pub struct CreditsPage {
    dialog: HtmlDialogElement,
}

/// A link that opens in a new tab, so the game stays open.
fn link(link: &Link, parent: &Element) {
    let Some(url) = &link.url else {
        element("span", "", &link.text, parent);
        return;
    };
    let anchor = element("a", "", &link.text, parent);
    set_attribute(&anchor, "href", url);
    set_attribute(&anchor, "target", "_blank");
    set_attribute(&anchor, "rel", "noopener");
}

/// One line with a name. Its value goes into the returned element.
fn line(name: &str, parent: &Element) -> Element {
    let line = element("p", "", "", parent);
    element("span", "ui-note", &format!("{name}: "), &line);
    line
}

impl CreditsPage {
    pub fn new(parent: &Element, pack: &[PackCredit]) -> Self {
        let dialog: HtmlDialogElement = element("dialog", "", "", parent).unchecked_into();
        dialog.set_id("credits");
        set_attribute(&dialog, "aria-labelledby", "credits-title");

        let head = element("div", "credits-head", "", &dialog);
        element("h1", "ui-title", "Credits", &head).set_id("credits-title");
        let page = dialog.clone();
        button("ui-button", "Close", &head, move || page.close());

        for entry in credits::entries(pack) {
            let title = element("h2", "ui-heading", "", &dialog);
            link(&entry.title, &title);
            for (name, text) in &entry.lines {
                element("span", "", text, &line(name, &dialog));
            }
            let licenses = line("License", &dialog);
            for (i, license) in entry.licenses.iter().enumerate() {
                if i > 0 {
                    element("span", "", ", ", &licenses);
                }
                link(license, &licenses);
            }
        }
        element("h2", "ui-heading", "Rust libraries", &dialog);
        let list = element("ul", "credits-libraries", "", &dialog);
        for (library, license) in credits::libraries() {
            let item = element("li", "", "", &list);
            link(&library, &item);
            element("span", "ui-note", &format!(" {license}"), &item);
        }
        element("h2", "ui-heading", "Legal notes", &dialog);
        for note in credits::NOTES {
            element("p", "", note, &dialog);
        }
        let details = element("details", "", "", &dialog);
        element("summary", "", "License text of the game", &details);
        element("pre", "", credits::LICENSE, &details);
        Self { dialog }
    }

    pub fn is_open(&self) -> bool {
        self.dialog.open()
    }

    pub fn open(&self) {
        if !self.is_open() {
            // It fails only for an element that is not in the page.
            let _ = self.dialog.show_modal();
            self.dialog.set_scroll_top(0);
        }
    }

    pub fn close(&self) {
        self.dialog.close();
    }
}
