//! Starts the service worker, which keeps the game for a start without a network (B-09).

use wasm_bindgen::prelude::*;

/// `cargo xtask offline` makes this file for the release page.
const WORKER_URL: &str = "sw.js";

/// The game works also if the browser refuses, for example in a private window.
pub fn start() {
    // `trunk serve` has a new page after each change of the code. A stored page would
    // only be in the way, and the dev page has no worker file.
    if cfg!(debug_assertions) {
        return;
    }
    let Some(window) = web_sys::window() else { return };
    let navigator = window.navigator();
    // The browser has this object only for pages with https and on localhost.
    if !js_sys::Reflect::has(&navigator, &"serviceWorker".into()).unwrap_or(false) {
        return;
    }
    let promise = navigator.service_worker().register(WORKER_URL);
    let failed = Closure::<dyn FnMut(JsValue)>::new(|error: JsValue| {
        web_sys::console::warn_2(&"The game will not start without a network:".into(), &error);
    });
    let _ = promise.catch(&failed);
    failed.forget();
}
