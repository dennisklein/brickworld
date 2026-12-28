//! Terrain. Makes the block terrain (WLD), its meshes and the Terrain tool (TER).
//!
//! This file is a stub: it has the functions that `brickgame` calls, and they do
//! nothing. The thread of this module replaces their bodies and keeps their names
//! and types. See `CLAUDE.md` for the rules.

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
