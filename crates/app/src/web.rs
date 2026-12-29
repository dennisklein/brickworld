//! The browser part: load, start the frame loop, and show an error that stops the game.

use crate::setup::{App, DevOptions, Loaded, build};
use brick_core::pack::BrickPack;
use brick_core::save::SaveStatus;
use brick_core::ui::FATAL_ID;
use wasm_bindgen::prelude::*;
use web_sys::{Document, Window};

/// A frame is never longer than this for the game, so a pause of the browser tab
/// does not move the camera through a wall.
const MAX_FRAME_SECONDS: f64 = 0.1;
/// The address of the brick pack, relative to the page (GEN-01).
const PACK_URL: &str = "pack/";

/// Starts the game. The page calls it one time.
pub fn start() {
    // The release build stops at a panic. The player must see why.
    std::panic::set_hook(Box::new(|info| {
        console_error_panic_hook::hook(info);
        show_fatal(&format!("The game stopped because of an error.\n\n{info}"));
    }));
    wasm_bindgen_futures::spawn_local(async {
        if let Err(message) = run().await {
            show_fatal(&message);
        }
    });
}

fn page() -> Result<(Window, Document), String> {
    let window = web_sys::window().ok_or("There is no browser window.")?;
    let document = window.document().ok_or("The window has no document.")?;
    Ok((window, document))
}

async fn run() -> Result<(), String> {
    let (window, document) = page()?;
    let dev = DevOptions::from_query(&window.location().search().unwrap_or_default());
    // B-09: the start screen shows before the pack loads.
    let start = brick_start::create_start_screen();
    let pack = load_pack(dev).await?;
    let render = brick_render::create_renderer().map_err(|error| error.to_string())?;
    let mut save = brick_save::create_save();
    let stored = save.load(&pack).await;
    // G-06: a new world gets a random seed.
    let seed = (js_sys::Math::random() * f64::from(u32::MAX)) as u32;
    let mut app = build(Loaded { pack, render, save, start, stored }, seed, dev);

    // What browser tests read. See `e2e/`.
    let root = document.document_element().ok_or("The document has no root element.")?;
    let set = move |name: &str, value: &str| drop(root.set_attribute(name, value));
    set("data-backend", "webgl2");
    set("data-pack-bricks", &app.game.pack.bricks().len().to_string());
    set("data-ready", "true");

    let frame = std::rc::Rc::new(std::cell::RefCell::new(None::<Closure<dyn FnMut(f64)>>));
    let again = frame.clone();
    let request = move |callback: &Closure<dyn FnMut(f64)>| {
        // The browser refuses only when the page closes.
        drop(window.request_animation_frame(callback.as_ref().unchecked_ref()));
    };
    let request_again = request.clone();
    let (mut last, mut frames, mut bricks, mut saved) = (None::<f64>, 0u64, usize::MAX, None);
    *frame.borrow_mut() = Some(Closure::new(move |now: f64| {
        let dt = last.map_or(0.0, |last| ((now - last) / 1000.0).clamp(0.0, MAX_FRAME_SECONDS));
        last = Some(now);
        let App { game, tools, features } = &mut app;
        game.frame(tools, features, dt);

        frames += 1;
        if frames % 30 == 1 {
            set("data-frames", &frames.to_string());
        }
        let count = game.world.player_brick_count();
        if count != bricks {
            bricks = count;
            set("data-bricks", &count.to_string());
        }
        // For the browser tests: the browser has the world as it is now.
        let idle = game.save.status() == SaveStatus::Idle;
        if saved != Some(idle) {
            saved = Some(idle);
            set("data-saved", if idle { "true" } else { "false" });
        }
        if let Some(callback) = again.borrow().as_ref() {
            request_again(callback);
        }
    }));
    if let Some(callback) = frame.borrow().as_ref() {
        request(callback);
    }
    Ok(())
}

async fn load_pack(dev: DevOptions) -> Result<BrickPack, String> {
    #[cfg(feature = "fixtures")]
    if dev.fixtures {
        return Ok(brick_fixtures::fixture_pack());
    }
    let _ = dev;
    brick_pack::load_brick_pack(PACK_URL).await.map_err(|error| error.to_string())
}

/// Shows a message above the game. The game does not continue after it.
fn show_fatal(message: &str) {
    let Ok((_, document)) = page() else { return };
    if let Some(root) = document.document_element() {
        drop(root.set_attribute("data-fatal", "true"));
    }
    if let Some(element) = document.get_element_by_id(FATAL_ID) {
        element.set_text_content(Some(message));
        drop(element.remove_attribute("hidden"));
    }
}
