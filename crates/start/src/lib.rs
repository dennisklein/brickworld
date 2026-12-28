//! Start screen. The start screen with load progress, the credits and offline use (B-09, B-10, G-25).
//!
//! This file is a stub: it has the functions that `brickgame` calls, and they do
//! nothing. The thread of this module replaces their bodies and keeps their names
//! and types. See `CLAUDE.md` for the rules.

use brick_core::game::StartScreen;
use brick_core::null::NullStart;

/// Makes the start screen. The game shows it before the brick pack loads.
///
/// STUB: shows nothing.
pub fn create_start_screen() -> Box<dyn StartScreen> {
    Box::new(NullStart)
}
