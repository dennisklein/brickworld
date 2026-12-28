//! The browser part: listens on the page and asks for the mouse.

use crate::labels::Labels;
use crate::tracker::{Modifiers, PageEffect, Tracker};
use brick_core::input::{Action, InputSource, InputState};
use brick_core::state::GameState;
use brick_core::ui::CANVAS_ID;
use js_sys::{Array, Function, Promise, Reflect};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::convert::FromWasmAbi;
use wasm_bindgen::prelude::*;
use web_sys::{
    AddEventListenerOptions, Document, Element, Event, EventTarget, HtmlElement, KeyboardEvent,
    MouseEvent, WheelEvent, Window,
};

/// The height of one line and of one page for wheels that count in these units.
const LINE_PIXELS: f64 = 100.0 / 3.0;
const PAGE_PIXELS: f64 = 800.0;

#[derive(Default)]
struct Shared {
    tracker: Tracker,
    labels: Labels,
}

type SharedRef = Rc<RefCell<Shared>>;

pub struct WebInput {
    shared: SharedRef,
    window: Window,
    document: Document,
    canvas: Element,
}

/// The time in seconds.
fn now(window: &Window) -> f64 {
    window.performance().map_or(0.0, |clock| clock.now() / 1000.0)
}

/// Listens until the page closes.
fn listen<E: FromWasmAbi + 'static>(
    target: &EventTarget,
    name: &str,
    handler: impl FnMut(E) + 'static,
) {
    let options = AddEventListenerOptions::new();
    // `prevent_default` has no effect in a passive listener.
    options.set_passive(false);
    // The game gets the event before a control of the page can stop it.
    options.set_capture(true);
    let closure = Closure::<dyn FnMut(E)>::new(handler);
    let callback = closure.as_ref().unchecked_ref();
    // It fails only for a callback that is not a function.
    let _ = target
        .add_event_listener_with_callback_and_add_event_listener_options(name, callback, &options);
    closure.forget();
}

/// True if the event is for a control that uses keys: a slider, a checkbox, a button.
fn is_control(event: &Event) -> bool {
    let target = event.target().and_then(|target| target.dyn_into::<Element>().ok());
    target.is_some_and(|t| t.matches("input, select, textarea, button, a").unwrap_or(false))
}

/// True if the player writes a text, so all keys belong to the page.
fn is_text(event: &Event) -> bool {
    let target = event.target().and_then(|target| target.dyn_into::<Element>().ok());
    let text = "textarea, input:not([type=range], [type=checkbox], [type=button])";
    target.is_some_and(|t| t.matches(text).unwrap_or(false))
}

/// Calls `requestPointerLock`. New browsers return a promise. Its error is not a
/// problem, because the loss or the start of the capture has its own event.
fn request_lock(canvas: &Element) {
    let method = Reflect::get(canvas, &"requestPointerLock".into());
    let Some(method) = method.ok().and_then(|m| m.dyn_into::<Function>().ok()) else { return };
    let Ok(result) = method.call0(canvas) else { return };
    if let Ok(promise) = result.dyn_into::<Promise>() {
        ignore_error(&promise);
    }
}

fn ignore_error(promise: &Promise) {
    let ignore = Closure::<dyn FnMut(JsValue)>::new(|_| {});
    let catch = Reflect::get(promise, &"catch".into());
    if let Some(catch) = catch.ok().and_then(|c| c.dyn_into::<Function>().ok()) {
        let _ = catch.call1(promise, &ignore.into_js_value());
    }
}

/// B-08: Chrome and Edge give the letters of all keys (`navigator.keyboard`).
fn load_layout(window: &Window, shared: &SharedRef) {
    let get = |object: &JsValue, name: &str| {
        Reflect::get(object, &name.into()).ok().filter(|value| !value.is_undefined())
    };
    let keyboard = get(window, "navigator").and_then(|navigator| get(&navigator, "keyboard"));
    let Some(keyboard) = keyboard else { return };
    let method = get(&keyboard, "getLayoutMap").and_then(|m| m.dyn_into::<Function>().ok());
    let promise = method
        .and_then(|method| method.call0(&keyboard).ok())
        .and_then(|promise| promise.dyn_into::<Promise>().ok());
    let Some(promise) = promise else { return };
    let shared = shared.clone();
    let learn = Closure::<dyn FnMut(JsValue)>::new(move |map: JsValue| {
        // The map is a list of pairs (code, text).
        let Ok(Some(pairs)) = js_sys::try_iter(&map) else { return };
        for pair in pairs.flatten() {
            let pair = Array::from(&pair);
            if let (Some(code), Some(text)) = (pair.get(0).as_string(), pair.get(1).as_string()) {
                shared.borrow_mut().labels.learn(&code, &text);
            }
        }
    });
    let then = get(&promise, "then").and_then(|t| t.dyn_into::<Function>().ok());
    if let Some(then) = then {
        let next = then.call1(&promise, &learn.into_js_value());
        if let Some(next) = next.ok().and_then(|next| next.dyn_into::<Promise>().ok()) {
            ignore_error(&next);
        }
    }
}

impl WebInput {
    /// Starts to listen on the page. It panics if the page has no canvas: `brickgame`
    /// shows the text then.
    pub fn new() -> Self {
        let window = web_sys::window().expect("a browser window");
        let document = window.document().expect("a document");
        let canvas = document.get_element_by_id(CANVAS_ID).expect("the canvas of the game");
        let input = Self { shared: SharedRef::default(), window, document, canvas };
        load_layout(&input.window, &input.shared);
        input.listen_keys();
        input.listen_mouse();
        input.listen_focus();
        input
    }

    fn listen_keys(&self) {
        let (shared, window) = (self.shared.clone(), self.window.clone());
        listen(&self.window, "keydown", move |event: KeyboardEvent| {
            if is_text(&event) || event.is_composing() {
                return;
            }
            let mut shared = shared.borrow_mut();
            let ctrl_or_alt = event.ctrl_key() || event.alt_key();
            let modifiers = Modifiers { ctrl_or_alt, meta: event.meta_key() };
            if !ctrl_or_alt && !event.shift_key() {
                shared.labels.learn(&event.code(), &event.key());
            }
            let effect = shared.tracker.key_down(
                &event.code(),
                event.repeat(),
                modifiers,
                is_control(&event),
                now(&window),
            );
            if effect == PageEffect::Prevent {
                event.prevent_default();
            }
        });
        let shared = self.shared.clone();
        listen(&self.window, "keyup", move |event: KeyboardEvent| {
            shared.borrow_mut().tracker.key_up(&event.code());
        });
    }

    fn listen_mouse(&self) {
        let (shared, window) = (self.shared.clone(), self.window.clone());
        let canvas = self.canvas.clone();
        listen(&self.canvas, "mousedown", move |event: MouseEvent| {
            // B-10: no scroll with the middle button and no selection.
            event.prevent_default();
            let mut borrowed = shared.borrow_mut();
            if borrowed.tracker.button_down(event.button()) {
                borrowed.tracker.capture_requested(now(&window));
                drop(borrowed);
                request_lock(&canvas);
            }
        });
        let shared = self.shared.clone();
        // On the window: the button can go up above a panel.
        listen(&self.window, "mouseup", move |event: MouseEvent| {
            let mut shared = shared.borrow_mut();
            if shared.tracker.locked() {
                // B-10: the side buttons do not leave the page.
                event.prevent_default();
            }
            shared.tracker.button_up(event.button());
        });
        let (shared, window) = (self.shared.clone(), self.window.clone());
        listen(&self.document, "mousemove", move |event: MouseEvent| {
            let (x, y) = (event.movement_x(), event.movement_y());
            shared.borrow_mut().tracker.mouse_move(x.into(), y.into(), now(&window));
        });
        let shared = self.shared.clone();
        listen(&self.canvas, "wheel", move |event: WheelEvent| {
            event.prevent_default();
            let unit = match event.delta_mode() {
                WheelEvent::DOM_DELTA_LINE => LINE_PIXELS,
                WheelEvent::DOM_DELTA_PAGE => PAGE_PIXELS,
                _ => 1.0,
            };
            // With Shift, some browsers turn the wheel movement to the side.
            let delta = if event.delta_y() == 0.0 { event.delta_x() } else { event.delta_y() };
            shared.borrow_mut().tracker.wheel(delta * unit);
        });
        for name in ["contextmenu", "auxclick", "dragstart"] {
            listen(&self.canvas, name, |event: Event| event.prevent_default());
        }
    }

    fn listen_focus(&self) {
        let (shared, window) = (self.shared.clone(), self.window.clone());
        listen(&self.window, "blur", move |event: Event| {
            // A control that loses the focus sends this event too.
            if event.target().is_some_and(|target| target.is_instance_of::<Window>()) {
                shared.borrow_mut().tracker.focus_lost(now(&window));
            }
        });
        let (shared, window) = (self.shared.clone(), self.window.clone());
        let document = self.document.clone();
        listen(&self.document, "visibilitychange", move |_: Event| {
            if document.hidden() {
                shared.borrow_mut().tracker.focus_lost(now(&window));
            }
        });
        let (shared, window) = (self.shared.clone(), self.window.clone());
        let (document, canvas) = (self.document.clone(), self.canvas.clone());
        listen(&self.document, "pointerlockchange", move |_: Event| {
            let locked = document.pointer_lock_element().as_ref() == Some(&canvas);
            if locked && let Some(active) = document.active_element() {
                // A control that keeps the focus would get the keys of the game.
                if let Ok(active) = active.dyn_into::<HtmlElement>() {
                    let _ = active.blur();
                }
            }
            shared.borrow_mut().tracker.lock_changed(locked, now(&window));
        });
    }
}

impl InputSource for WebInput {
    fn poll(&mut self, state: &mut GameState, input: &mut InputState) {
        let mut shared = self.shared.borrow_mut();
        shared.tracker.drain(input);
        state.pointer_locked = shared.tracker.locked();
        if shared.tracker.must_release() {
            drop(shared);
            self.release_pointer();
        } else if shared.tracker.retry_capture(now(&self.window)) {
            drop(shared);
            request_lock(&self.canvas);
        }
    }

    fn capture_pointer(&mut self) {
        self.shared.borrow_mut().tracker.capture_requested(now(&self.window));
        request_lock(&self.canvas);
    }

    fn release_pointer(&mut self) {
        self.shared.borrow_mut().tracker.release_requested();
        self.document.exit_pointer_lock();
    }

    fn key_label(&self, action: Action) -> String {
        self.shared.borrow().labels.of_action(action)
    }
}
