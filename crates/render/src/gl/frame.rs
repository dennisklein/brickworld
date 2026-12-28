//! The uniform block `Frame` of `shaders/frame.glsl`.

use brick_core::colors::COLORS;
use bytemuck::{Pod, Zeroable};

/// The same layout as in the shader: std140, only groups of four values.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct FrameBlock {
    pub view_projection: [f32; 16],
    pub shadow_matrix: [[f32; 16]; 3],
    pub shadow_texel: [f32; 4],
    pub right: [f32; 4],
    pub up: [f32; 4],
    pub forward: [f32; 4],
    pub to_sun: [f32; 4],
    pub sun: [f32; 4],
    pub ambient_up: [f32; 4],
    pub ambient_down: [f32; 4],
    pub zenith: [f32; 4],
    pub horizon: [f32; 4],
    pub below: [f32; 4],
    pub ranges: [f32; 4],
    pub options: [f32; 4],
    pub palette: [[f32; 4]; COLORS.len()],
}
