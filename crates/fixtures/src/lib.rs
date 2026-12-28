//! Fixture bricks, a flat terrain and a simple snap engine. They are for tests and for
//! dev mode, so each module can work without the brick pack, the terrain and the snap
//! engine of the game.
//!
//! RULE (GEN-02). A fixture brick is not an LDraw model, and the game never shows a
//! substitute for a brick. Thus:
//!
//! - A module crate can use this crate only below `[dev-dependencies]`.
//! - The `brickgame` crate uses it only with the cargo feature `fixtures`. The
//!   release build does not have that feature, and a browser test examines that the
//!   release file has no fixture brick.
//!
//! All ids of fixture bricks start with [`FIXTURE_PREFIX`].

mod bricks;
mod snap;
mod terrain;

pub use bricks::{FIXTURE_PREFIX, fixture_pack};
pub use snap::BoxSnap;
pub use terrain::FlatTerrain;
