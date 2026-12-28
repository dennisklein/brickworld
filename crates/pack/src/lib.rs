//! Brick pack. Loads the brick pack (B-01) that `tools/brickpack` makes from LDraw data.
//!
//! This file is a stub: it has the functions that `brickgame` calls, and they do
//! nothing. The thread of this module replaces their bodies and keeps their names
//! and types. See `CLAUDE.md` for the rules.

use brick_core::pack::BrickPack;

/// Why the pack did not load.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackError(pub String);

impl std::fmt::Display for PackError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "the brick pack did not load: {}", self.0)
    }
}

impl std::error::Error for PackError {}

/// Loads the pack files from `base_url`, for example `"pack/"`. The address is
/// relative to the page, because the page is not at the root of its host (GEN-01).
///
/// STUB: gives an empty pack. GEN-02: the game never shows a substitute for a brick,
/// so a file that is missing or wrong is an error, not an empty pack.
pub async fn load_brick_pack(base_url: &str) -> Result<BrickPack, PackError> {
    let _ = base_url;
    Ok(BrickPack::default())
}
