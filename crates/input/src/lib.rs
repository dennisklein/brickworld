//! Input. Reads keyboard and mouse and makes actions from them (CAM, B-03, B-08, G-15).
//!
//! - `tracker.rs` has the rules: which browser event becomes which action.
//! - `labels.rs` has the texts on the keys (B-08).
//! - `web.rs` listens on the page and gives the events to the two. It has no rules.
//!
//! What the user of the actions must know:
//! - Key actions also come while the mouse is free, because the keys of the pickers
//!   must work then. A reader examines `GameState::accepts_game_input`.
//! - Mouse buttons, the wheel and `look` come only while the mouse is captured.
//! - Esc: the browser frees the mouse and `Cancel` comes in the same frame, in which
//!   `pointer_locked` is already false. The next Esc gives one more `Cancel`.
//! - `look` is the movement of the mouse without the setting `mouse_sensitivity`.
//!   `brick_core::flight::turn` applies it.

use brick_core::input::InputSource;

// Only the browser part and the tests use the rules.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod labels;
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod tracker;
#[cfg(target_arch = "wasm32")]
mod web;

/// Makes the input source. It listens on the page and captures the mouse on the
/// canvas with the id [`brick_core::ui::CANVAS_ID`]. On the developer PC, it sends no
/// actions.
pub fn create_input() -> Box<dyn InputSource> {
    #[cfg(target_arch = "wasm32")]
    {
        Box::new(web::WebInput::new())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        Box::new(brick_core::null::NullInput)
    }
}
