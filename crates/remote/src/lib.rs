//! Remote control. Remote control of an object in the world (REM).
//!
//! This file is a stub: it has the functions that `brickgame` calls, and they do
//! nothing. The thread of this module replaces their bodies and keeps their names
//! and types. See `CLAUDE.md` for the rules.

use brick_core::game::Feature;
use brick_core::null::NullFeature;

/// Makes the remote control.
///
/// STUB: does nothing.
pub fn create_remote() -> Box<dyn Feature> {
    Box::new(NullFeature)
}
