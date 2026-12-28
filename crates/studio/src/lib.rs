//! Studio. The studio: build an object, set its front, put it into the world (OBJ).
//!
//! This file is a stub: it has the functions that `brickgame` calls, and they do
//! nothing. The thread of this module replaces their bodies and keeps their names
//! and types. See `CLAUDE.md` for the rules.

use brick_core::game::Feature;
use brick_core::null::NullFeature;

/// Makes the studio.
///
/// STUB: does nothing.
pub fn create_studio() -> Box<dyn Feature> {
    Box::new(NullFeature)
}
