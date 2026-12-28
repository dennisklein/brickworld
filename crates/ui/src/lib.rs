//! UI. The HTML layer above the game: main panel, pickers, crosshair, prompts (UI).
//!
//! - `model.rs` has the texts of the panel and of the help. It has no browser calls.
//! - `flow.rs` says when the mouse is captured and when "Click to continue" shows.
//! - `web/` makes the HTML and changes it only where a value changed. Clicks go into a
//!   list of [`Command`](command::Command)s, and `update` does them in the next frame.
//! - `style.css` is the shared style.
//!
//! # HTML of other modules
//!
//! [`UiHost::mount`] gives the id of an empty `<div>`. The mouse goes through it to the
//! game, but not through the elements with these classes. Use them, so all parts look
//! the same:
//!
//! | Class | Use |
//! | --- | --- |
//! | `ui-panel` | A box with a dark background, for example the studio panel |
//! | `ui-screen` | Fills a `Full` slot with a dark background |
//! | `ui-title` | The title of a panel or screen |
//! | `ui-heading` | The title of a part of a panel |
//! | `ui-row` | One line: a name (first child) and its value (second child) |
//! | `ui-button` | On a `<button>`. `ui-button-main` makes it yellow |
//! | `ui-buttons` | A line of buttons |
//! | `ui-setting` | On a `<label>` with a name, a value and an `<input>` |
//! | `ui-key` | On a `<kbd>`: the text of a key |
//! | `ui-note` | Small text |
//!
//! The element with the id [`PANEL_LINKS_ID`] is an empty line of buttons at the end of
//! the main panel. The credits button goes there (G-25).

use brick_core::ui::UiHost;

// Only the browser part and the tests use these modules.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod command;
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod flow;
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod model;
#[cfg(target_arch = "wasm32")]
mod web;

/// The id of the line in the main panel for buttons of other modules.
pub const PANEL_LINKS_ID: &str = "ui-panel-links";

/// Makes the UI in the element with the id [`brick_core::ui::UI_ROOT_ID`]. On the
/// developer PC, it shows nothing.
pub fn create_ui() -> Box<dyn UiHost> {
    #[cfg(target_arch = "wasm32")]
    {
        Box::new(web::WebUi::new())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        Box::new(brick_core::null::NullUi)
    }
}
