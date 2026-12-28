//! Terrain. Makes the block terrain (WLD), its meshes, its scenery and the Terrain
//! tool (TER).
//!
//! | File          | Content                                                              |
//! | ------------- | -------------------------------------------------------------------- |
//! | `generate.rs` | The ground from the seed: heights, layers, deep spots                |
//! | `blocks.rs`   | The cells that the player changed, and the reader for all cells      |
//! | `mesh.rs`     | The mesh of a chunk                                                  |
//! | `scenery.rs`  | Trees and plants                                                     |
//! | `world.rs`    | The `Terrain` service: loads and changes chunks in small parts       |
//! | `clock.rs`    | The time, for the limit of the work in one frame                     |

mod blocks;
mod clock;
mod generate;
mod mesh;
mod scenery;
mod world;

use brick_core::null::NullTool;
use brick_core::state::ToolId;
use brick_core::terrain::Terrain;
use brick_core::tools::Tool;

/// Makes the terrain of the world with this seed (G-06).
pub fn create_terrain(seed: u32) -> Box<dyn Terrain> {
    Box::new(world::BlockTerrain::new(seed))
}

/// Makes the Terrain tool (TER-01 to TER-10).
///
/// STUB: a tool that does nothing.
pub fn terrain_tool() -> Box<dyn Tool> {
    Box::new(NullTool(ToolId::Terrain))
}
