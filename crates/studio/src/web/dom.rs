//! Small helpers for HTML elements.

use wasm_bindgen::prelude::*;
use web_sys::{Document, Element, Event, HtmlButtonElement};

/// The document of the page.
pub fn document() -> Document {
    web_sys::window().and_then(|window| window.document()).expect("a document")
}

/// Makes an element with a text at the end of `parent`.
pub fn element(tag: &str, class: &str, text: &str, parent: &Element) -> Element {
    // The names are fixed texts of this crate, so the browser accepts them.
    let element = document().create_element(tag).expect("a correct element name");
    element.set_class_name(class);
    element.set_text_content(Some(text));
    parent.append_child(&element).expect("the parent takes elements");
    element
}

/// Makes a line with a name, and returns the element for its value.
pub fn row(name: &str, parent: &Element) -> Element {
    let row = element("div", "ui-row", "", parent);
    element("span", "", name, &row);
    element("span", "", "", &row)
}

/// Makes a button.
pub fn button(name: &str, class: &str, parent: &Element) -> HtmlButtonElement {
    let class = format!("ui-button {class}");
    let button: HtmlButtonElement =
        element("button", &class, &format!("{name} "), parent).unchecked_into();
    button.set_type("button");
    button
}

/// Sets the text of an element.
pub fn set_text(element: &Element, text: &str) {
    element.set_text_content(Some(text));
}

/// Shows or hides an element.
pub fn set_shown(element: &Element, shown: bool) {
    let _ = element.toggle_attribute_with_force("hidden", !shown);
}

/// Listens to an event of the element until the page closes.
pub fn listen(target: &Element, name: &str, handler: impl FnMut(Event) + 'static) {
    let closure = Closure::<dyn FnMut(Event)>::new(handler);
    // It fails only for a callback that is not a function.
    let _ = target.add_event_listener_with_callback(name, closure.as_ref().unchecked_ref());
    closure.forget();
}
