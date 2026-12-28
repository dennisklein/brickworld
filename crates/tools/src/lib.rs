//! Brick tools. The Brick, Paint and Delete tools (PRT, COL, G-02, G-26, C-10).
//!
//! This file is a stub: it has the functions that `brickgame` calls, and they do
//! nothing. The thread of this module replaces their bodies and keeps their names
//! and types. See `CLAUDE.md` for the rules.

use brick_core::null::NullTool;
use brick_core::state::ToolId;
use brick_core::tools::Tool;

/// Makes the Brick, Paint and Delete tools.
///
/// STUB: tools that do nothing.
pub fn brick_tools() -> Vec<Box<dyn Tool>> {
    [ToolId::Brick, ToolId::Paint, ToolId::Delete]
        .map(|id| Box::new(NullTool(id)) as Box<dyn Tool>)
        .into()
}
