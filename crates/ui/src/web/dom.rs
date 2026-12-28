//! Small helpers for HTML elements.

use wasm_bindgen::prelude::*;
use web_sys::{Document, Element, Event};

/// The document of the page.
pub fn document() -> Document {
    web_sys::window().and_then(|window| window.document()).expect("a document")
}

/// Makes an element at the end of `parent`.
pub fn element(tag: &str, class: &str, parent: &Element) -> Element {
    // The names are fixed texts of this crate, so the browser accepts them.
    let element = document().create_element(tag).expect("a correct element name");
    if !class.is_empty() {
        element.set_class_name(class);
    }
    parent.append_child(&element).expect("the parent takes elements");
    element
}

/// Makes an element with a text at the end of `parent`.
pub fn text_element(tag: &str, class: &str, text: &str, parent: &Element) -> Element {
    let made = element(tag, class, parent);
    made.set_text_content(Some(text));
    made
}

/// Sets an attribute. It fails only for a wrong name, and the names are fixed.
pub fn set_attribute(element: &Element, name: &str, value: &str) {
    let _ = element.set_attribute(name, value);
}

/// Shows or hides an element.
pub fn set_shown(element: &Element, shown: bool) {
    let _ = element.toggle_attribute_with_force("hidden", !shown);
}

/// Listens to an event of the element and of all elements in it, until the page closes.
pub fn listen(target: &Element, name: &str, handler: impl FnMut(Event) + 'static) {
    let closure = Closure::<dyn FnMut(Event)>::new(handler);
    // It fails only for a callback that is not a function.
    let _ = target.add_event_listener_with_callback(name, closure.as_ref().unchecked_ref());
    closure.forget();
}

/// The value of the attribute `name` of the element of this event, or of the nearest
/// element around it that has the attribute.
pub fn event_attribute(event: &Event, name: &str) -> Option<String> {
    let target = event.target()?.dyn_into::<Element>().ok()?;
    target.closest(&format!("[{name}]")).ok()??.get_attribute(name)
}

/// The text of an element. It changes the page only when the text changes.
pub struct Text {
    element: Element,
    shown: String,
}

impl Text {
    /// The text of this element, which is empty now.
    pub fn new(element: Element) -> Self {
        Self { element, shown: String::new() }
    }

    /// Shows the text. True if it changed.
    pub fn set(&mut self, text: &str) -> bool {
        let changed = self.shown != text;
        if changed {
            self.shown = text.to_string();
            self.element.set_text_content(Some(text));
        }
        changed
    }
}
