//! Terrain. Makes the block terrain (WLD), its meshes, its scenery and the Terrain
//! tool (TER).
//!
//! | File          | Content                                                              |
//! | ------------- | -------------------------------------------------------------------- |
//! | `generate.rs` | The ground from the seed: heights, layers, deep spots                |
//! | `blocks.rs`   | The cells that the player changed, and the reader for all cells      |
//! | `mesh.rs`     | The mesh of a chunk                                                  |
//! | `scenery.rs`  | Trees and plants                                                     |

// The service that uses these modules is still a stub.
#![allow(dead_code)]

mod blocks;
mod generate;
mod mesh;
mod scenery;

use brick_core::null::{NullTerrain, NullTool};
use brick_core::state::ToolId;
use brick_core::terrain::Terrain;
use brick_core::tools::Tool;

/// Makes the terrain of the world with this seed (G-06).
///
/// STUB: a world without blocks.
pub fn create_terrain(seed: u32) -> Box<dyn Terrain> {
    Box::new(NullTerrain::new(seed))
}

/// Makes the Terrain tool (TER-01 to TER-10).
///
/// STUB: a tool that does nothing.
pub fn terrain_tool() -> Box<dyn Tool> {
    Box::new(NullTool(ToolId::Terrain))
}
