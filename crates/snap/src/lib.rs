//! Snap engine. Finds where a brick connects and what it hits (SNP, G-01 to G-05).
//!
//! This file is a stub: it has the functions that `brickgame` calls, and they do
//! nothing. The thread of this module replaces their bodies and keeps their names
//! and types. See `CLAUDE.md` for the rules.

use brick_core::null::NullSnap;
use brick_core::snap::SnapEngine;

/// Makes the snap engine.
///
/// STUB: an engine that finds no connection and no collision.
pub fn create_snap() -> Box<dyn SnapEngine> {
    Box::new(NullSnap)
}
