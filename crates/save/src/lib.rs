//! Save. Keeps the world and the preferences in the browser, and as a file
//! (SAV-01 to SAV-04, G-06, G-07, G-24, G-28, B-06).
//!
//! - `format`: the bytes of the world file.
//! - `preferences`: the text of the preferences.
//! - `service`: when the game saves, and what the world buttons do. No browser calls.
//! - `browser`: IndexedDB, the lock between tabs, the download, the file dialog, the
//!   question and the notice.
//!
//! The module shows its own messages. A caller of the buttons does not ask the player.

use brick_core::pack::BrickPack;
use brick_core::save::{SaveService, WorldSave};

// Only the browser part and the tests use these.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod format;
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod preferences;
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod service;

#[cfg(target_arch = "wasm32")]
mod browser;

#[cfg(test)]
mod testing;

/// Makes the save service. On the developer PC there is no browser, so the service
/// stores nothing there.
pub fn create_save() -> Box<dyn SaveService> {
    #[cfg(target_arch = "wasm32")]
    return Box::new(service::Saver::new(browser::WebBrowser::new()));
    #[cfg(not(target_arch = "wasm32"))]
    Box::new(brick_core::null::NullSave)
}

/// The bytes of `save.bin` for a world (B-06). The button "Open world" reads them.
/// Tests and tools make world files with it.
pub fn world_file(save: &WorldSave, pack: &BrickPack) -> Vec<u8> {
    format::encode(save, &format::UnknownBricks::default(), pack)
}

/// The world of a `save.bin`, without the bricks that the pack does not have. `None`:
/// the bytes are not a world that this version can read.
pub fn read_world_file(file: &[u8], pack: &BrickPack) -> Option<WorldSave> {
    format::decode(file, &format::PartIds::new(pack)).ok().map(|(save, _)| save)
}
