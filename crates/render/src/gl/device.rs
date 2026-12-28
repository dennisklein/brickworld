//! Small helpers around the calls of WebGL: programs, buffers and vertex layouts.

use crate::RenderError;
use glow::HasContext;

fn error(text: impl Into<String>) -> RenderError {
    RenderError(text.into())
}

/// Files that each shader program contains.
const FRAME: &str = include_str!("../shaders/frame.glsl");

/// A shader program and its uniforms.
pub struct Program {
    pub id: glow::Program,
    uniforms: Vec<(String, glow::UniformLocation)>,
}

impl Program {
    /// Compiles a program. `defines` selects a variant, for example `["GLASS"]`.
    pub fn new(
        gl: &glow::Context,
        name: &str,
        defines: &[&str],
        vertex: &[&str],
        fragment: &[&str],
    ) -> Result<Self, RenderError> {
        let mut head =
            String::from("#version 300 es\nprecision highp float;\nprecision highp int;\n");
        for define in defines {
            head += &format!("#define {define}\n");
        }
        // SAFETY: the calls use only objects of this context, and it is current.
        unsafe {
            let id = gl.create_program().map_err(error)?;
            for (kind, parts) in [(glow::VERTEX_SHADER, vertex), (glow::FRAGMENT_SHADER, fragment)]
            {
                let shader = gl.create_shader(kind).map_err(error)?;
                gl.shader_source(shader, &format!("{head}{FRAME}{}", parts.concat()));
                gl.compile_shader(shader);
                gl.attach_shader(id, shader);
                if !gl.get_shader_compile_status(shader) {
                    let log = gl.get_shader_info_log(shader);
                    return Err(error(format!("shader {name} {defines:?}: {log}")));
                }
                // The program keeps the shader until the program goes away.
                gl.delete_shader(shader);
            }
            gl.link_program(id);
            if !gl.get_program_link_status(id) {
                let log = gl.get_program_info_log(id);
                return Err(error(format!("program {name} {defines:?}: {log}")));
            }
            gl.use_program(Some(id));
            if let Some(block) = gl.get_uniform_block_index(id, "Frame") {
                gl.uniform_block_binding(id, block, 0);
            }
            let mut uniforms = Vec::new();
            for index in 0..gl.get_active_uniforms(id) {
                let Some(uniform) = gl.get_active_uniform(id, index) else { continue };
                // The values of the block have no location.
                if let Some(location) = gl.get_uniform_location(id, &uniform.name) {
                    uniforms.push((uniform.name, location));
                }
            }
            Ok(Self { id, uniforms })
        }
    }

    /// The location of a uniform. WebGL ignores a call with `None`.
    pub fn at(&self, name: &str) -> Option<&glow::UniformLocation> {
        self.uniforms.iter().find(|(known, _)| known == name).map(|(_, location)| location)
    }
}

/// One value of a vertex or of an instance.
#[derive(Clone, Copy)]
pub struct Attribute {
    pub location: u32,
    pub count: i32,
    pub kind: u32,
    /// How the shader reads the value.
    pub read: Read,
    pub offset: i32,
}

/// How a shader reads a value.
#[derive(Clone, Copy, PartialEq)]
pub enum Read {
    /// As a number.
    Float,
    /// As a part of the largest value of its type: 0 to 1, or -1 to 1.
    Normalized,
    /// As an integer.
    Integer,
}

/// Describes a value of a vertex.
pub const fn attribute(location: u32, count: i32, kind: u32, read: Read, offset: i32) -> Attribute {
    Attribute { location, count, kind, read, offset }
}

/// Connects values of the bound array buffer to the bound vertex array. `start` is the
/// first byte. With `per_instance`, a value is for one instance, not for one vertex.
pub fn connect(
    gl: &glow::Context,
    attributes: &[Attribute],
    stride: usize,
    start: usize,
    per_instance: bool,
) {
    for a in attributes {
        let (stride, offset) = (stride as i32, start as i32 + a.offset);
        // SAFETY: the buffer is bound, and the layout agrees with its Rust type.
        unsafe {
            gl.enable_vertex_attrib_array(a.location);
            if a.read == Read::Integer {
                gl.vertex_attrib_pointer_i32(a.location, a.count, a.kind, stride, offset);
            } else {
                let normalized = a.read == Read::Normalized;
                gl.vertex_attrib_pointer_f32(
                    a.location, a.count, a.kind, normalized, stride, offset,
                );
            }
            gl.vertex_attrib_divisor(a.location, u32::from(per_instance));
        }
    }
}

/// Makes a buffer with this content.
pub fn buffer(gl: &glow::Context, target: u32, data: &[u8]) -> Result<glow::Buffer, RenderError> {
    // SAFETY: the buffer is new.
    unsafe {
        let buffer = gl.create_buffer().map_err(error)?;
        gl.bind_buffer(target, Some(buffer));
        gl.buffer_data_u8_slice(target, data, glow::STATIC_DRAW);
        Ok(buffer)
    }
}

/// Makes a vertex array and leaves it bound.
pub fn vertex_array(gl: &glow::Context) -> Result<glow::VertexArray, RenderError> {
    // SAFETY: the vertex array is new.
    unsafe {
        let array = gl.create_vertex_array().map_err(error)?;
        gl.bind_vertex_array(Some(array));
        Ok(array)
    }
}
