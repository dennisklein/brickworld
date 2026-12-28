//! Brick pack. Loads the brick pack (B-01) that `tools/brickpack` makes from LDraw data.
//!
//! [`format`] has the layout of the files. The build tool writes them with
//! [`format::encode`], and the page reads them with [`format::decode`], so the two
//! sides cannot differ. `web.rs` gets the files from the web server.

use brick_core::pack::BrickPack;

pub mod format;
#[cfg(target_arch = "wasm32")]
mod web;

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
/// GEN-02: the game never shows a substitute for a brick, so a file that is missing
/// or wrong is an error, not an empty pack.
#[cfg(target_arch = "wasm32")]
pub async fn load_brick_pack(base_url: &str) -> Result<BrickPack, PackError> {
    web::load(base_url).await
}

/// Only a browser can load the pack. Tests on the developer PC use [`format::decode`].
#[cfg(not(target_arch = "wasm32"))]
pub async fn load_brick_pack(base_url: &str) -> Result<BrickPack, PackError> {
    Err(PackError(format!("{base_url} needs a browser")))
}
