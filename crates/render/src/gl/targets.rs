//! The images that the renderer draws into before the result goes to the screen.

use crate::RenderError;
use crate::quality::Quality;
use crate::view::CASCADES;
use glow::HasContext;

/// The number of steps of the glow image. Each one is half as large as the one before.
const GLOW_STEPS: u32 = 5;

fn error(text: impl Into<String>) -> RenderError {
    RenderError(text.into())
}

/// A color format for images that can be drawn into.
#[derive(Clone, Copy)]
pub struct ColorFormat {
    internal: u32,
    format: u32,
    kind: u32,
}

const BYTES: ColorFormat =
    ColorFormat { internal: glow::RGBA8, format: glow::RGBA, kind: glow::UNSIGNED_BYTE };

/// The best format of this computer for light that is brighter than white. Without one,
/// highlights stop at white, and the game still works.
pub fn light_format(gl: &glow::Context) -> ColorFormat {
    let extensions = gl.supported_extensions();
    if extensions.contains("EXT_color_buffer_float") {
        let (format, kind) = (glow::RGB, glow::UNSIGNED_INT_10F_11F_11F_REV);
        ColorFormat { internal: glow::R11F_G11F_B10F, format, kind }
    } else if extensions.contains("EXT_color_buffer_half_float") {
        ColorFormat { internal: glow::RGBA16F, format: glow::RGBA, kind: glow::HALF_FLOAT }
    } else {
        BYTES
    }
}

/// An image that a shader can read, and the framebuffer that draws into it.
pub struct Image {
    pub framebuffer: glow::Framebuffer,
    pub texture: glow::Texture,
    pub width: i32,
    pub height: i32,
}

impl Image {
    fn new(
        gl: &glow::Context,
        format: ColorFormat,
        width: i32,
        height: i32,
    ) -> Result<Self, RenderError> {
        let (width, height) = (width.max(1), height.max(1));
        // SAFETY: the objects are new.
        unsafe {
            let texture = texture_2d(gl, format, width, height, glow::LINEAR)?;
            let framebuffer = gl.create_framebuffer().map_err(error)?;
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(framebuffer));
            gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(texture),
                0,
            );
            Ok(Self { framebuffer, texture, width, height })
        }
    }

    fn delete(&self, gl: &glow::Context) {
        // SAFETY: the owner goes away with this call.
        unsafe {
            gl.delete_framebuffer(self.framebuffer);
            gl.delete_texture(self.texture);
        }
    }
}

/// SAFETY: the context must be current.
unsafe fn texture_2d(
    gl: &glow::Context,
    format: ColorFormat,
    width: i32,
    height: i32,
    filter: u32,
) -> Result<glow::Texture, RenderError> {
    // SAFETY: the texture is new, and it has no content yet.
    unsafe {
        let texture = gl.create_texture().map_err(error)?;
        gl.active_texture(glow::TEXTURE0);
        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            format.internal as i32,
            width,
            height,
            0,
            format.format,
            format.kind,
            glow::PixelUnpackData::Slice(None),
        );
        for (name, value) in [
            (glow::TEXTURE_MIN_FILTER, filter),
            (glow::TEXTURE_MAG_FILTER, filter),
            (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
            (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
        ] {
            gl.tex_parameter_i32(glow::TEXTURE_2D, name, value as i32);
        }
        Ok(texture)
    }
}

/// All images that depend on the size of the canvas.
pub struct Targets {
    pub width: i32,
    pub height: i32,
    pub quality: Quality,
    /// The scene, with some samples for each pixel (VIS-06).
    pub scene: glow::Framebuffer,
    scene_buffers: [glow::Renderbuffer; 2],
    /// The scene with one sample for each pixel.
    pub light: Image,
    /// Only the depth of the scene, for the contact shading.
    pub depth: Option<(glow::Framebuffer, glow::Texture)>,
    /// VIS-03: the contact shading in half size, two images for the blur filter.
    pub contact: Vec<Image>,
    pub glow: Vec<Image>,
}

impl Targets {
    pub fn new(
        gl: &glow::Context,
        format: ColorFormat,
        quality: Quality,
        width: i32,
        height: i32,
    ) -> Result<Self, RenderError> {
        // SAFETY: the objects are new and belong to this context.
        unsafe {
            let samples = quality.samples.min(gl.get_parameter_i32(glow::MAX_SAMPLES));
            let scene = gl.create_framebuffer().map_err(error)?;
            let scene_buffers = [
                gl.create_renderbuffer().map_err(error)?,
                gl.create_renderbuffer().map_err(error)?,
            ];
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(scene));
            let set = |samples: i32| {
                for (buffer, internal, attachment) in [
                    (scene_buffers[0], format.internal, glow::COLOR_ATTACHMENT0),
                    (scene_buffers[1], glow::DEPTH_COMPONENT24, glow::DEPTH_ATTACHMENT),
                ] {
                    gl.bind_renderbuffer(glow::RENDERBUFFER, Some(buffer));
                    gl.renderbuffer_storage_multisample(
                        glow::RENDERBUFFER,
                        samples,
                        internal,
                        width,
                        height,
                    );
                    gl.framebuffer_renderbuffer(
                        glow::FRAMEBUFFER,
                        attachment,
                        glow::RENDERBUFFER,
                        Some(buffer),
                    );
                }
                gl.check_framebuffer_status(glow::FRAMEBUFFER) == glow::FRAMEBUFFER_COMPLETE
            };
            // A computer that cannot smooth this format draws with one sample.
            if !set(samples) && !set(0) {
                return Err(error("the graphics card cannot draw into the scene image"));
            }

            let light = Image::new(gl, format, width, height)?;
            let half = |n: i32| (n + 1) / 2;
            let (mut depth, mut contact) = (None, Vec::new());
            if quality.contact {
                let kind = ColorFormat {
                    internal: glow::DEPTH_COMPONENT24,
                    format: glow::DEPTH_COMPONENT,
                    kind: glow::UNSIGNED_INT,
                };
                let texture = texture_2d(gl, kind, width, height, glow::NEAREST)?;
                let framebuffer = gl.create_framebuffer().map_err(error)?;
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(framebuffer));
                gl.framebuffer_texture_2d(
                    glow::FRAMEBUFFER,
                    glow::DEPTH_ATTACHMENT,
                    glow::TEXTURE_2D,
                    Some(texture),
                    0,
                );
                gl.draw_buffers(&[glow::NONE]);
                gl.read_buffer(glow::NONE);
                depth = Some((framebuffer, texture));
                for _ in 0..2 {
                    contact.push(Image::new(gl, BYTES, half(width), half(height))?);
                }
            }
            let mut glow = Vec::new();
            if quality.bloom {
                for step in 1..=GLOW_STEPS {
                    glow.push(Image::new(gl, format, width >> step, height >> step)?);
                }
            }
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            Ok(Self { width, height, quality, scene, scene_buffers, light, depth, contact, glow })
        }
    }

    pub fn delete(&self, gl: &glow::Context) {
        // SAFETY: the owner goes away with this call.
        unsafe {
            gl.delete_framebuffer(self.scene);
            self.scene_buffers.iter().for_each(|buffer| gl.delete_renderbuffer(*buffer));
            if let Some((framebuffer, texture)) = self.depth {
                gl.delete_framebuffer(framebuffer);
                gl.delete_texture(texture);
            }
        }
        self.light.delete(gl);
        self.contact.iter().chain(&self.glow).for_each(|image| image.delete(gl));
    }
}

/// The shadow maps (VIS-02), as the layers of one texture.
pub struct ShadowMaps {
    pub size: u32,
    pub texture: glow::Texture,
    pub framebuffers: Vec<glow::Framebuffer>,
}

impl ShadowMaps {
    pub fn new(gl: &glow::Context, size: u32) -> Result<Self, RenderError> {
        // SAFETY: the objects are new and belong to this context.
        unsafe {
            let texture = gl.create_texture().map_err(error)?;
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D_ARRAY, Some(texture));
            gl.tex_storage_3d(
                glow::TEXTURE_2D_ARRAY,
                1,
                glow::DEPTH_COMPONENT24,
                size as i32,
                size as i32,
                CASCADES as i32,
            );
            for (name, value) in [
                (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
                (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_COMPARE_MODE, glow::COMPARE_REF_TO_TEXTURE),
                (glow::TEXTURE_COMPARE_FUNC, glow::LEQUAL),
            ] {
                gl.tex_parameter_i32(glow::TEXTURE_2D_ARRAY, name, value as i32);
            }
            let mut framebuffers = Vec::new();
            for layer in 0..CASCADES {
                let framebuffer = gl.create_framebuffer().map_err(error)?;
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(framebuffer));
                gl.framebuffer_texture_layer(
                    glow::FRAMEBUFFER,
                    glow::DEPTH_ATTACHMENT,
                    Some(texture),
                    0,
                    layer as i32,
                );
                gl.draw_buffers(&[glow::NONE]);
                gl.read_buffer(glow::NONE);
                framebuffers.push(framebuffer);
            }
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            Ok(Self { size, texture, framebuffers })
        }
    }

    pub fn delete(&self, gl: &glow::Context) {
        // SAFETY: the owner goes away with this call.
        unsafe {
            self.framebuffers.iter().for_each(|framebuffer| gl.delete_framebuffer(*framebuffer));
            gl.delete_texture(self.texture);
        }
    }
}
