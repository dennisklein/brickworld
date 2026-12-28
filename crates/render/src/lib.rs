//! Rendering. Draws the world with WebGL 2 (GEN-01): plastic look, shadows, glass,
//! sky, studio floor, ghost and overlays (VIS, C-05, C-08, C-09, G-04, G-16, G-22).
//!
//! | File           | Content                                                        |
//! | -------------- | -------------------------------------------------------------- |
//! | `view.rs`      | camera, clip volumes, shadow maps, the edge of the world       |
//! | `bricks.rs`    | the bricks of the world in groups of equal shapes              |
//! | `chunk.rs`     | terrain meshes and previews of blocks                          |
//! | `shapes.rs`    | studs and tubes of terrain                                     |
//! | `overlay.rs`   | boxes of overlays                                              |
//! | `sky.rs`       | the skies and their light                                      |
//! | `quality.rs`   | keeps the frame rate                                           |
//! | `gl/`          | all calls of WebGL. `gl/mod.rs` has the order of the passes    |
//! | `shaders/`     | the shader programs. `light.glsl` has the plastic look         |
//!
//! The code that calls WebGL compiles only for WebAssembly. On the developer PC,
//! [`create_renderer`] gives a renderer that draws nothing, so tests can run.
//!
//! The example `gallery` is a page that shows all parts of the look without the other
//! modules. See `examples/gallery.rs`.
//!
//! ADDRESS. `?quality=0` in the address of the page keeps the best quality at each
//! frame rate. The steps go from 0 to 5. Use it for screenshots: a browser without a
//! graphics card starts with the fastest step.

use brick_core::render::RenderHost;

// Only the WebGL code and the tests use these files.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod bricks;
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod chunk;
#[cfg(target_arch = "wasm32")]
mod gl;
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod overlay;
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod quality;
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod shapes;
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod sky;
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod view;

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
        Ok(Box::new(gl::GlRenderer::new()?))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        Ok(Box::new(brick_core::null::NullRender))
    }
}
