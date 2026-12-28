//! UI. The HTML layer above the game: main panel, pickers, crosshair, prompts (UI).
//!
//! This file is a stub: it has the functions that `brickgame` calls, and they do
//! nothing. The thread of this module replaces their bodies and keeps their names
//! and types. See `CLAUDE.md` for the rules.

use brick_core::null::NullUi;
use brick_core::ui::UiHost;

/// Makes the UI in the element with the id [`brick_core::ui::UI_ROOT_ID`].
///
/// STUB: a UI that shows nothing.
pub fn create_ui() -> Box<dyn UiHost> {
    Box::new(NullUi)
}
