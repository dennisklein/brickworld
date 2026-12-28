//! Rendering. Draws the world with WebGL 2 (GEN-01): plastic look, shadows, glass,
//! sky, studio, ghost and overlays (VIS, G-10 to G-17, C-05, C-06).
//!
//! This file is a stub: it has the function that `brickgame` calls. The stub renderer
//! in `plain.rs` draws bricks and terrain meshes with flat colors, so the other
//! threads see their work. It has no ghost, no overlays, no shadows, no glass and no
//! levels of detail. The Rendering thread replaces it and keeps the name and type of
//! [`create_renderer`]. See `CLAUDE.md` for the rules.
//!
//! The code that calls WebGL compiles only for WebAssembly. On the developer PC,
//! [`create_renderer`] gives a renderer that draws nothing, so tests can run.

use brick_core::render::RenderHost;

// The WebGL renderer that replaces the stub uses these files.
#[allow(dead_code)]
mod bricks;
#[allow(dead_code)]
mod chunk;
#[allow(dead_code)]
mod overlay;
#[allow(dead_code)]
mod quality;
#[allow(dead_code)]
mod shapes;
#[allow(dead_code)]
mod sky;
#[allow(dead_code)]
mod view;
// Only the WebGL code and the tests use the mesh functions.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod mesh;
#[cfg(target_arch = "wasm32")]
mod plain;

/// Why the renderer did not start, as a text for the player.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenderError(pub String);

impl std::fmt::Display for RenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "the renderer did not start: {}", self.0)
    }
}

impl std::error::Error for RenderError {}

/// Makes the renderer on the canvas with the id [`brick_core::ui::CANVAS_ID`].
/// It fails when the browser has no WebGL 2.
pub fn create_renderer() -> Result<Box<dyn RenderHost>, RenderError> {
    #[cfg(target_arch = "wasm32")]
    {
        Ok(Box::new(plain::PlainRenderer::new()?))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        Ok(Box::new(brick_core::null::NullRender))
    }
}
