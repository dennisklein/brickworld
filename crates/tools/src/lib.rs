//! Brick tools: the Brick, Paint and Delete tools (PRT, COL, SNP-10, SNP-11, C-03, C-06).
//!
//! | Tool   | Left button                         | Right button    | File        |
//! | ------ | ----------------------------------- | --------------- | ----------- |
//! | Brick  | places a brick                      | deletes a brick | `brick.rs`  |
//! | Paint  | paints blocks and bricks while down | nothing         | `paint.rs`  |
//! | Delete | deletes a brick                     | nothing         | `delete.rs` |
//!
//! The rules for connections are in the snap engine, and the rules for the change from
//! one tool to a different one (G-08) are in `GameState::press_tool`. The tools here
//! join the two with the camera, the world and the renderer. The Brick tool is the same
//! in the world and in the studio (OBJ-07).

mod aim;
mod brick;
mod delete;
mod paint;
#[cfg(test)]
mod testing;

use brick_core::tools::Tool;

/// Makes the Brick, Paint and Delete tools.
pub fn brick_tools() -> Vec<Box<dyn Tool>> {
    vec![
        Box::new(brick::BrickTool::default()),
        Box::new(paint::PaintTool::default()),
        Box::new(delete::DeleteTool::default()),
    ]
}
