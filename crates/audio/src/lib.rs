//! Sound. Sound effects for build actions (G-25).
//!
//! This file is a stub: it has the functions that `brickgame` calls, and they do
//! nothing. The thread of this module replaces their bodies and keeps their names
//! and types. See `CLAUDE.md` for the rules.

use brick_core::game::Feature;
use brick_core::null::NullFeature;

/// Makes the sound module. It reads the changes of each frame and plays sounds.
///
/// STUB: does nothing.
pub fn create_audio() -> Box<dyn Feature> {
    Box::new(NullFeature)
}
