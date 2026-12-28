//! Small helpers for HTML elements.

use wasm_bindgen::prelude::*;
use web_sys::{Document, Element};

/// The document of the page.
pub fn document() -> Document {
    web_sys::window().and_then(|window| window.document()).expect("a document")
}

/// Makes an element with a text at the end of `parent`.
pub fn element(tag: &str, class: &str, text: &str, parent: &Element) -> Element {
    // The names are fixed texts of this crate, so the browser accepts them.
    let element = document().create_element(tag).expect("a correct element name");
    if !class.is_empty() {
        element.set_class_name(class);
    }
    if !text.is_empty() {
        element.set_text_content(Some(text));
    }
    parent.append_child(&element).expect("the parent takes elements");
    element
}

/// Makes a button.
pub fn button(class: &str, text: &str, parent: &Element, click: impl FnMut() + 'static) -> Element {
    let button = element("button", class, text, parent);
    set_attribute(&button, "type", "button");
    let closure = Closure::<dyn FnMut()>::new(click);
    // It fails only for a callback that is not a function.
    let _ = button.add_event_listener_with_callback("click", closure.as_ref().unchecked_ref());
    closure.forget();
    button
}

/// Sets an attribute. It fails only for a wrong name, and the names are fixed.
pub fn set_attribute(element: &Element, name: &str, value: &str) {
    let _ = element.set_attribute(name, value);
}

/// Shows or hides an element.
pub fn set_shown(element: &Element, shown: bool) {
    let _ = element.toggle_attribute_with_force("hidden", !shown);
}
