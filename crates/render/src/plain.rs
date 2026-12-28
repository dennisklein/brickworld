//! The stub renderer: flat colors with one light. See `lib.rs`.

use crate::RenderError;
use crate::mesh::{MeshData, VERTEX_FLOATS, brick_mesh, sky_color, terrain_mesh, view_projection};
use brick_core::render::{GhostSpec, Overlay, RenderFrame, RenderHost, TerrainChunkMesh};
use brick_core::state::Place;
use brick_core::terrain::ChunkPos;
use brick_core::ui::CANVAS_ID;
use brick_core::world::EventCursor;
use glow::HasContext;
use std::collections::HashMap;
use wasm_bindgen::JsCast;
use web_sys::{HtmlCanvasElement, WebGl2RenderingContext};

const VERTEX_SHADER: &str = r"#version 300 es
layout(location = 0) in vec3 a_position;
layout(location = 1) in vec3 a_normal;
layout(location = 2) in vec3 a_color;
uniform mat4 u_view_projection;
uniform vec3 u_offset;
out vec3 v_color;
void main() {
    float light = 0.55 + 0.45 * max(dot(normalize(a_normal), normalize(vec3(0.4, 0.8, 0.45))), 0.0);
    v_color = a_color * light;
    gl_Position = u_view_projection * vec4(a_position + u_offset, 1.0);
}";

const FRAGMENT_SHADER: &str = r"#version 300 es
precision mediump float;
in vec3 v_color;
out vec4 color;
void main() {
    color = vec4(v_color, 1.0);
}";

/// A mesh in WebGL buffers.
struct GpuMesh {
    vertex_array: glow::VertexArray,
    buffers: [glow::Buffer; 2],
    index_count: i32,
    origin: brick_core::glam::DVec3,
}

pub struct PlainRenderer {
    gl: glow::Context,
    canvas: HtmlCanvasElement,
    program: glow::Program,
    view_projection: Option<glow::UniformLocation>,
    offset: Option<glow::UniformLocation>,
    chunks: HashMap<ChunkPos, GpuMesh>,
    bricks: Option<GpuMesh>,
    /// What the brick mesh shows: the reader of world events, and the place.
    cursor: EventCursor,
    place: Option<Place>,
    fps: f32,
}

fn error(text: impl Into<String>) -> RenderError {
    RenderError(text.into())
}

impl PlainRenderer {
    pub fn new() -> Result<Self, RenderError> {
        let document = web_sys::window().and_then(|window| window.document());
        let canvas = document
            .and_then(|document| document.get_element_by_id(CANVAS_ID))
            .and_then(|element| element.dyn_into::<HtmlCanvasElement>().ok())
            .ok_or_else(|| error("the page has no canvas"))?;
        let context = canvas
            .get_context("webgl2")
            .ok()
            .flatten()
            .and_then(|context| context.dyn_into::<WebGl2RenderingContext>().ok())
            .ok_or_else(|| error("this browser has no WebGL 2"))?;
        let gl = glow::Context::from_webgl2_context(context);
        // SAFETY: the calls use only objects of this context, and it is current.
        let program = unsafe {
            let program = gl.create_program().map_err(error)?;
            for (kind, source) in
                [(glow::VERTEX_SHADER, VERTEX_SHADER), (glow::FRAGMENT_SHADER, FRAGMENT_SHADER)]
            {
                let shader = gl.create_shader(kind).map_err(error)?;
                gl.shader_source(shader, source);
                gl.compile_shader(shader);
                if !gl.get_shader_compile_status(shader) {
                    return Err(error(gl.get_shader_info_log(shader)));
                }
                gl.attach_shader(program, shader);
            }
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                return Err(error(gl.get_program_info_log(program)));
            }
            gl.enable(glow::DEPTH_TEST);
            gl.enable(glow::CULL_FACE);
            program
        };
        // SAFETY: as above.
        let (view_projection, offset) = unsafe {
            (
                gl.get_uniform_location(program, "u_view_projection"),
                gl.get_uniform_location(program, "u_offset"),
            )
        };
        Ok(Self {
            gl,
            canvas,
            program,
            view_projection,
            offset,
            chunks: HashMap::new(),
            bricks: None,
            cursor: EventCursor::default(),
            place: None,
            fps: 0.0,
        })
    }

    fn upload(&self, data: &MeshData) -> Option<GpuMesh> {
        if data.indices.is_empty() {
            return None;
        }
        let gl = &self.gl;
        let stride = (VERTEX_FLOATS * size_of::<f32>()) as i32;
        // SAFETY: the buffers are new, and the attribute layout agrees with `MeshData`.
        unsafe {
            let vertex_array = gl.create_vertex_array().ok()?;
            let buffers = [gl.create_buffer().ok()?, gl.create_buffer().ok()?];
            gl.bind_vertex_array(Some(vertex_array));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(buffers[0]));
            gl.buffer_data_u8_slice(
                glow::ARRAY_BUFFER,
                bytemuck::cast_slice(&data.vertices),
                glow::STATIC_DRAW,
            );
            for attribute in 0..3 {
                gl.enable_vertex_attrib_array(attribute);
                let start = attribute as i32 * 3 * size_of::<f32>() as i32;
                gl.vertex_attrib_pointer_f32(attribute, 3, glow::FLOAT, false, stride, start);
            }
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(buffers[1]));
            let indices = bytemuck::cast_slice(&data.indices);
            gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, indices, glow::STATIC_DRAW);
            gl.bind_vertex_array(None);
            Some(GpuMesh {
                vertex_array,
                buffers,
                index_count: data.indices.len() as i32,
                origin: data.origin,
            })
        }
    }

    fn delete(&self, mesh: GpuMesh) {
        // SAFETY: the objects belong to this context and nothing uses them after this.
        unsafe {
            self.gl.delete_vertex_array(mesh.vertex_array);
            for buffer in mesh.buffers {
                self.gl.delete_buffer(buffer);
            }
        }
    }

    /// Makes the canvas as large as its place on the page. Gives width / height.
    fn resize(&self) -> f32 {
        let ratio = web_sys::window().map_or(1.0, |window| window.device_pixel_ratio()).min(2.0);
        let width = ((f64::from(self.canvas.client_width()) * ratio) as u32).max(1);
        let height = ((f64::from(self.canvas.client_height()) * ratio) as u32).max(1);
        if (self.canvas.width(), self.canvas.height()) != (width, height) {
            self.canvas.set_width(width);
            self.canvas.set_height(height);
        }
        // SAFETY: a plain state call.
        unsafe { self.gl.viewport(0, 0, width as i32, height as i32) };
        width as f32 / height as f32
    }
}

impl RenderHost for PlainRenderer {
    fn set_terrain_chunk(&mut self, chunk: ChunkPos, mesh: Option<TerrainChunkMesh>) {
        if let Some(old) = self.chunks.remove(&chunk) {
            self.delete(old);
        }
        if let Some(new) = mesh.and_then(|mesh| self.upload(&terrain_mesh(&mesh))) {
            self.chunks.insert(chunk, new);
        }
    }

    fn set_ghost(&mut self, _ghost: Option<GhostSpec>) {}

    fn set_overlay(&mut self, _owner: &'static str, _overlay: Option<Overlay>) {}

    fn render(&mut self, frame: &RenderFrame) {
        if frame.dt > 0.0 {
            let now = (1.0 / frame.dt) as f32;
            self.fps = if self.fps == 0.0 { now } else { self.fps * 0.95 + now * 0.05 };
        }
        // The brick mesh is made again after each change. The real renderer does better.
        let place = frame.state.place;
        let changed =
            frame.world.events_since(&mut self.cursor).is_none_or(|events| !events.is_empty());
        if changed || self.place != Some(place) {
            self.place = Some(place);
            if let Some(old) = self.bricks.take() {
                self.delete(old);
            }
            self.bricks = self.upload(&brick_mesh(frame.world, frame.pack, place));
        }

        let aspect = self.resize();
        let matrix = view_projection(&frame.camera, aspect);
        let [r, g, b] = sky_color(place, frame.state.settings.night_sky);
        let terrain = self.chunks.values().filter(|_| place != Place::Studio);
        let gl = &self.gl;
        // SAFETY: all objects belong to this context.
        unsafe {
            gl.clear_color(r, g, b, 1.0);
            gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
            gl.use_program(Some(self.program));
            gl.uniform_matrix_4_f32_slice(
                self.view_projection.as_ref(),
                false,
                &matrix.to_cols_array(),
            );
            for mesh in terrain.chain(&self.bricks) {
                let offset = (mesh.origin - frame.camera.pos).as_vec3();
                gl.uniform_3_f32(self.offset.as_ref(), offset.x, offset.y, offset.z);
                gl.bind_vertex_array(Some(mesh.vertex_array));
                gl.draw_elements(glow::TRIANGLES, mesh.index_count, glow::UNSIGNED_INT, 0);
            }
            gl.bind_vertex_array(None);
        }
    }

    fn fps(&self) -> f32 {
        self.fps
    }
}
