//! Save. Keeps the world and the preferences in the browser, and as a file (SAV, B-05, B-06, G-24).
//!
//! This file is a stub: it has the functions that `brickgame` calls, and they do
//! nothing. The thread of this module replaces their bodies and keeps their names
//! and types. See `CLAUDE.md` for the rules.

use brick_core::null::NullSave;
use brick_core::save::SaveService;

#[allow(dead_code)]
mod format;
#[allow(dead_code)]
mod preferences;
#[allow(dead_code)]
mod service;

#[cfg(test)]
mod testing;

/// Makes the save service.
///
/// STUB: a service that stores nothing and loads nothing.
pub fn create_save() -> Box<dyn SaveService> {
    Box::new(NullSave)
}
