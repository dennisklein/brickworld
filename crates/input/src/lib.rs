//! Input. Reads keyboard and mouse and makes actions from them (CAM, B-03, B-08, G-15).
//!
//! This file is a stub: it has the functions that `brickgame` calls, and they do
//! nothing. The thread of this module replaces their bodies and keeps their names
//! and types. See `CLAUDE.md` for the rules.

use brick_core::input::InputSource;
use brick_core::null::NullInput;

/// Makes the input source. It listens on the page and captures the mouse on the
/// canvas with the id [`brick_core::ui::CANVAS_ID`].
///
/// STUB: a source that sends no actions.
pub fn create_input() -> Box<dyn InputSource> {
    Box::new(NullInput)
}
