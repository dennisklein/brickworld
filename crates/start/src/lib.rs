//! Start screen. The start screen, the credits page and offline use (B-02, B-09, B-11, G-25).
//!
//! - `credits.rs` has the content of the credits page. It has no browser calls.
//! - `progress.rs` says when the world around the player is there.
//! - `web/` makes the HTML. `start.css` is its style. It does not use the style of
//!   `brick-ui` before the game runs, because the start screen shows first.
//! - `sw.js` is the service worker: it keeps the files of the game in the browser, so
//!   the game starts without a network. Rust cannot replace it, because the browser
//!   accepts only a script file. `cargo xtask offline` writes the file list into it
//!   (`dist/sw.js`), and `web/offline.rs` starts it.

use brick_core::game::StartScreen;

// Only the browser part and the tests use these modules.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod credits;
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod progress;
#[cfg(target_arch = "wasm32")]
mod web;

/// Makes the start screen. The game shows it before the brick pack loads. On the
/// developer PC, it shows nothing.
pub fn create_start_screen() -> Box<dyn StartScreen> {
    #[cfg(target_arch = "wasm32")]
    {
        Box::new(web::WebStart::new())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        Box::new(brick_core::null::NullStart)
    }
}
