//! The renderer. This part calls WebGL 2. The other files of the crate prepare the
//! data and have the tests.
//!
//! ONE FRAME
//!
//! ```text
//! 1. shadow maps        depth of what the sun sees, 3 maps from near to far
//! 2. scene              opaque bricks, blocks and studs, then the sky
//! 3. contact shading    reads the depth of the scene, multiplies the scene
//! 4. glass              studio floor, transparent bricks and blocks, previews, ghost
//! 5. glow               only bright highlights
//! 6. screen             brightness and sRGB
//! ```
//!
//! The scene has some samples for each pixel, so the edges are smooth (VIS-06). Its
//! colors are linear and can be brighter than white.

mod device;
mod frame;
mod meshes;
mod targets;

use crate::RenderError;
use crate::bricks::{
    BrickInstance, BrickList, GroupKey, Groups, PartInfo, VisibleBrick, part_infos,
    pose_from_camera, studio_area,
};
use crate::chunk::{chunk_data, preview_mesh};
use crate::overlay::box_data;
use crate::quality::{QualityControl, STEPS};
use crate::sky::{TO_SUN, linear_palette, sky_of};
use crate::view::{
    CASCADES, Cascade, ClipVolume, FAR, NEAR, View, cascade_radii, distance_to_box, fade_range,
    fit_cascade,
};
use brick_core::glam::{DQuat, DVec3, Mat4, Vec2, Vec3};
use brick_core::render::{
    GhostSpec, GhostState, Overlay, RenderFrame, RenderHost, TerrainChunkMesh,
};
use brick_core::state::Place;
use brick_core::terrain::ChunkPos;
use brick_core::ui::CANVAS_ID;
use brick_core::units::AUTOSAVE_DELAY_SECONDS;
use device::{Attribute, Program, Read, attribute, connect};
use frame::FrameBlock;
use glow::HasContext;
use meshes::{BoxMesh, ChunkMesh, DetailShapes, PartMesh, StudShape};
use std::cell::Cell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use targets::{ColorFormat, ShadowMaps, Targets, light_format};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;
use web_sys::{HtmlCanvasElement, WebGl2RenderingContext, WebGlContextAttributes};

/// VIS-07: up to this distance in LDU, a stud has its fine shape.
const FINE_STUDS: f32 = 700.0;
/// VIS-07: a stud becomes flat between these distances. After it, it is an image.
const FLAT_STUDS: (f32, f32) = (1700.0, 2400.0);
/// VIS-07: after this distance, a brick has its simple shape.
const SIMPLE_BRICKS: f32 = 2600.0;
/// The size of the grid on the studio floor, from its middle to its edge.
const FLOOR_SIZE: f32 = 2600.0;
/// The opacity of a preview of blocks (TER-09).
const PREVIEW_OPACITY: f32 = 0.62;
/// The green and the red of the ghost (PRT-02), linear.
const GHOST_VALID: [f32; 3] = [0.05, 0.75, 0.16];
const GHOST_INVALID: [f32; 3] = [0.95, 0.045, 0.03];
/// The name of the graphics card without the need for a permission.
const UNMASKED_RENDERER: u32 = 0x9246;

const INSTANCE: [Attribute; 3] = [
    attribute(3, 3, glow::FLOAT, Read::Float, 0),
    attribute(4, 4, glow::SHORT, Read::Normalized, 12),
    attribute(5, 1, glow::UNSIGNED_INT, Read::Integer, 20),
];

fn error(text: impl Into<String>) -> RenderError {
    RenderError(text.into())
}

/// All shader programs. They compile at the start, so an error shows immediately.
struct Programs {
    brick: Program,
    brick_glass: Program,
    brick_ghost: Program,
    brick_depth: Program,
    terrain: Program,
    terrain_glass: Program,
    terrain_depth: Program,
    detail: Program,
    detail_glass: Program,
    detail_depth: Program,
    overlay_face: Program,
    overlay_line: Program,
    floor: Program,
    sky: Program,
    contact: Program,
    contact_blur: Program,
    contact_apply: Program,
    glow_down: Program,
    glow_up: Program,
    screen: Program,
}

impl Programs {
    fn new(gl: &glow::Context) -> Result<Self, RenderError> {
        macro_rules! file {
            ($name:literal) => {
                include_str!(concat!("../shaders/", $name))
            };
        }
        let light = file!("light.glsl");
        let cell = file!("cell.glsl");
        let depth = file!("depth.frag");
        let brick = |defines: &[&str]| {
            let fragment = [light, file!("brick.frag")];
            Program::new(gl, "brick", defines, &[file!("brick.vert")], &fragment)
        };
        let terrain = |defines: &[&str]| {
            let fragment = [light, cell, file!("terrain.frag")];
            Program::new(gl, "terrain", defines, &[file!("terrain.vert")], &fragment)
        };
        let detail = |defines: &[&str]| {
            let fragment = [light, file!("detail.frag")];
            Program::new(gl, "detail", defines, &[cell, file!("detail.vert")], &fragment)
        };
        let shadow =
            |name: &str, vertex: &[&str]| Program::new(gl, name, &["DEPTH"], vertex, &[depth]);
        let screen = |name: &str, fragment: &[&str]| {
            Program::new(gl, name, &[], &[file!("screen.vert")], fragment)
        };
        let overlay = |name: &str, vertex: &str| {
            Program::new(gl, name, &[], &[vertex], &[file!("overlay.frag")])
        };
        Ok(Self {
            brick: brick(&[])?,
            brick_glass: brick(&["GLASS"])?,
            brick_ghost: brick(&["GHOST"])?,
            brick_depth: shadow("brick depth", &[file!("brick.vert")])?,
            terrain: terrain(&[])?,
            terrain_glass: terrain(&["GLASS"])?,
            terrain_depth: shadow("terrain depth", &[file!("terrain.vert")])?,
            detail: detail(&[])?,
            detail_glass: detail(&["GLASS"])?,
            detail_depth: shadow("detail depth", &[cell, file!("detail.vert")])?,
            overlay_face: overlay("overlay face", file!("overlay_face.vert"))?,
            overlay_line: overlay("overlay line", file!("overlay_line.vert"))?,
            floor: Program::new(
                gl,
                "floor",
                &[],
                &[file!("floor.vert")],
                &[light, file!("floor.frag")],
            )?,
            sky: screen("sky", &[light, file!("sky.frag")])?,
            contact: screen("contact", &[light, file!("contact.frag")])?,
            contact_blur: screen("contact blur", &[file!("contact_blur.frag")])?,
            contact_apply: screen("contact apply", &[file!("contact_apply.frag")])?,
            glow_down: screen("glow down", &[file!("bloom_down.frag")])?,
            glow_up: screen("glow up", &[file!("bloom_up.frag")])?,
            screen: screen("screen", &[file!("final.frag")])?,
        })
    }
}

/// The shapes of a brick pack. A shape goes to the graphics card when a brick needs it.
#[derive(Default)]
struct Parts {
    infos: Vec<PartInfo>,
    /// Two levels of detail for each brick. `None`: not loaded yet.
    meshes: Vec<[Option<PartMesh>; 2]>,
}

/// What an overlay looks like on the graphics card.
struct OverlayMesh {
    blocks: Option<ChunkMesh>,
    boxes: BoxMesh,
}

/// A shadow map and what it shows.
#[derive(Clone, Copy)]
struct Shadow {
    cascade: Cascade,
    radius: f32,
    /// The world changed after the last drawing.
    old: bool,
}

/// The ranges of the groups of one pass in the instance buffer.
type Ranges = Vec<(GroupKey, Range<usize>)>;

pub struct GlRenderer {
    gl: glow::Context,
    /// The browser took the graphics card away.
    lost: Rc<Cell<bool>>,
    canvas: HtmlCanvasElement,
    format: ColorFormat,
    programs: Programs,
    shapes: DetailShapes,
    frame_block: glow::Buffer,
    instance_buffer: glow::Buffer,
    /// A vertex array without content, for shapes that the shader makes.
    empty: glow::VertexArray,
    targets: Option<Targets>,
    shadow_maps: ShadowMaps,
    shadows: [Option<Shadow>; CASCADES],
    shadow_place: bool,
    parts: Parts,
    bricks: BrickList,
    visible: Vec<VisibleBrick>,
    groups: Groups,
    instances: Vec<BrickInstance>,
    chunks: HashMap<ChunkPos, ChunkMesh>,
    overlays: HashMap<&'static str, OverlayMesh>,
    ghost: Option<GhostSpec>,
    quality: QualityControl,
    frame_number: u64,
}

/// The value of `quality` in the address, for example `?quality=0` for the best
/// quality at each frame rate. Screenshots and tests use it.
fn fixed_quality() -> Option<usize> {
    let query = web_sys::window()?.location().search().ok()?;
    let mut names = query.trim_start_matches('?').split('&');
    names.find_map(|part| part.strip_prefix("quality="))?.parse().ok()
}

impl GlRenderer {
    pub fn new() -> Result<Self, RenderError> {
        let document = web_sys::window().and_then(|window| window.document());
        let canvas = document
            .and_then(|document| document.get_element_by_id(CANVAS_ID))
            .and_then(|element| element.dyn_into::<HtmlCanvasElement>().ok())
            .ok_or_else(|| error("the page has no canvas"))?;
        // The renderer has its own depth and its own smooth edges.
        let attributes = WebGlContextAttributes::new();
        attributes.set_alpha(false);
        attributes.set_depth(false);
        attributes.set_antialias(false);
        attributes.set_power_preference(web_sys::WebGlPowerPreference::HighPerformance);
        let context = canvas
            .get_context_with_context_options("webgl2", &attributes)
            .ok()
            .flatten()
            .and_then(|context| context.dyn_into::<WebGl2RenderingContext>().ok())
            .ok_or_else(|| error("this browser has no WebGL 2"))?;
        let lost = reload_after_a_lost_context(&canvas);
        let gl = glow::Context::from_webgl2_context(context);
        let format = light_format(&gl);
        let programs = Programs::new(&gl)?;

        let quality = match fixed_quality() {
            Some(step) => QualityControl::new(step, true),
            // Without a graphics card, the best quality has only some frames per second.
            None if is_software(&gl) => QualityControl::new(STEPS.len() - 1, false),
            None => QualityControl::new(0, false),
        };
        let shadow_maps = ShadowMaps::new(&gl, quality.quality().shadow_map)?;
        let shapes = DetailShapes::new(&gl)?;
        // SAFETY: the objects are new and belong to this context.
        let (frame_block, instance_buffer, empty) = unsafe {
            (
                gl.create_buffer().map_err(error)?,
                gl.create_buffer().map_err(error)?,
                gl.create_vertex_array().map_err(error)?,
            )
        };
        for program in [
            &programs.brick,
            &programs.brick_glass,
            &programs.brick_ghost,
            &programs.terrain,
            &programs.terrain_glass,
            &programs.detail,
            &programs.detail_glass,
            &programs.floor,
        ] {
            // SAFETY: a plain state call. The shadow maps are always at texture unit 1.
            unsafe {
                gl.use_program(Some(program.id));
                gl.uniform_1_i32(program.at("u_shadow_map"), 1);
            }
        }
        Ok(Self {
            gl,
            lost,
            canvas,
            format,
            programs,
            shapes,
            frame_block,
            instance_buffer,
            empty,
            targets: None,
            shadow_maps,
            shadows: [None; CASCADES],
            shadow_place: false,
            parts: Parts::default(),
            bricks: BrickList::default(),
            visible: Vec::new(),
            groups: Groups::default(),
            instances: Vec::new(),
            chunks: HashMap::new(),
            overlays: HashMap::new(),
            ghost: None,
            quality,
            frame_number: 0,
        })
    }

    // ---- Preparation ----

    /// Makes the canvas as large as its place on the page, and the images agree with it
    /// and with the quality. False when the images are not possible.
    fn prepare_targets(&mut self) -> bool {
        let ratio = web_sys::window().map_or(1.0, |window| window.device_pixel_ratio()).min(2.0);
        let width = ((f64::from(self.canvas.client_width()) * ratio) as u32).max(1);
        let height = ((f64::from(self.canvas.client_height()) * ratio) as u32).max(1);
        if (self.canvas.width(), self.canvas.height()) != (width, height) {
            self.canvas.set_width(width);
            self.canvas.set_height(height);
        }
        let quality = self.quality.quality();
        let scaled = |n: u32| ((n as f32 * quality.scale).round() as i32).max(1);
        let size = (scaled(width), scaled(height));
        let fits = |t: &Targets| (t.width, t.height) == size && t.quality == quality;
        if self.targets.as_ref().is_some_and(fits) {
            return true;
        }
        if let Some(old) = self.targets.take() {
            old.delete(&self.gl);
        }
        self.targets = Targets::new(&self.gl, self.format, quality, size.0, size.1).ok();
        if self.shadow_maps.size != quality.shadow_map
            && let Ok(new) = ShadowMaps::new(&self.gl, quality.shadow_map)
        {
            self.shadow_maps.delete(&self.gl);
            self.shadow_maps = new;
            self.shadows = [None; CASCADES];
        }
        self.targets.is_some()
    }

    /// Selects the shadow maps that this frame draws again. The near map follows the
    /// camera. The other maps are larger than necessary, so they can wait.
    fn plan_shadows(&mut self, camera: DVec3, forward: Vec3, render_distance: u32) -> Vec<usize> {
        let to_sun = TO_SUN.normalize();
        let size = self.shadow_maps.size;
        let mut plan = Vec::new();
        for (i, radius) in cascade_radii(render_distance as f32).into_iter().enumerate() {
            let shift = if i == 0 { forward * radius * 0.6 } else { Vec3::ZERO };
            let center = camera + shift.as_dvec3();
            let cascade = fit_cascade(center, radius, to_sun, size);
            let redraw = match &self.shadows[i] {
                Some(now) if now.radius == radius => {
                    let moved = now.cascade.anchor.distance(cascade.anchor) as f32;
                    let limit = if i == 0 { 0.0 } else { radius * 0.08 };
                    // Not all maps in the same frame.
                    let turn = self.frame_number % [1, 2, 4][i] == [0, 0, 1][i];
                    moved > limit || (now.old && turn)
                }
                _ => true,
            };
            if redraw {
                self.shadows[i] = Some(Shadow { cascade, radius, old: false });
                plan.push(i);
            }
        }
        plan
    }

    fn write_frame_block(&self, frame: &RenderFrame, view: &View, targets: &Targets) {
        let four = |v: Vec3, w: f32| [v.x, v.y, v.z, w];
        let (state, sky) = (frame.state, sky_of(frame.state));
        let camera = frame.camera.pos;
        // From clip space to the texture: -1 to 1 becomes 0 to 1.
        let to_texture =
            Mat4::from_translation(Vec3::splat(0.5)) * Mat4::from_scale(Vec3::splat(0.5));
        let mut shadow_matrix = [[0.0; 16]; CASCADES];
        let mut shadow_texel = [0.0, 0.0, 0.0, self.shadow_maps.size as f32];
        for (i, shadow) in self.shadows.iter().flatten().enumerate() {
            shadow_matrix[i] = (to_texture * shadow.cascade.matrix_for(camera)).to_cols_array();
            shadow_texel[i] = shadow.cascade.texel;
        }
        let fade = match state.place {
            Place::Studio => (1e9, 2e9),
            _ => fade_range(state.settings.render_distance),
        };
        let detail = targets.quality.detail;
        let on = |setting: bool| f32::from(u8::from(setting));
        let settings = &state.settings;
        let (width, height) = (targets.width as f32, targets.height as f32);
        let block = FrameBlock {
            view_projection: view.view_projection.to_cols_array(),
            shadow_matrix,
            shadow_texel,
            right: four(view.right * view.tangent.0, 0.0),
            up: four(view.up * view.tangent.1, 0.0),
            forward: four(view.forward, 2.0 * view.tangent.1 / height),
            to_sun: four(TO_SUN.normalize(), 0.0),
            sun: four(sky.sun, 0.0),
            ambient_up: four(sky.ambient_up, 0.0),
            ambient_down: four(sky.ambient_down, 0.0),
            zenith: four(sky.zenith, sky.stars),
            horizon: four(sky.horizon, sky.disc.0),
            below: four(sky.below, sky.disc.1),
            ranges: [fade.0, fade.1, FLAT_STUDS.0 * detail, FLAT_STUDS.1 * detail],
            options: [on(settings.block_seams), on(settings.alternating_colors), width, height],
            palette: linear_palette(),
        };
        let gl = &self.gl;
        // SAFETY: the type has the layout of the block in the shader.
        unsafe {
            gl.bind_buffer(glow::UNIFORM_BUFFER, Some(self.frame_block));
            let data = bytemuck::bytes_of(&block);
            gl.buffer_data_u8_slice(glow::UNIFORM_BUFFER, data, glow::DYNAMIC_DRAW);
            gl.bind_buffer_base(glow::UNIFORM_BUFFER, 0, Some(self.frame_block));
        }
    }

    // ---- Bricks ----

    /// Loads the shapes that the groups need.
    fn load_parts(&mut self, frame: &RenderFrame, keys: impl Iterator<Item = GroupKey>) {
        for key in keys {
            let Some(def) = frame.pack.bricks().get(key.part) else { continue };
            let slot = &mut self.parts.meshes[key.part][key.lod];
            if slot.is_none() {
                *slot = PartMesh::new(&self.gl, &def.lods[key.lod]).ok();
            }
        }
    }

    fn draw_part(&self, program: &Program, key: GroupKey, start: usize, count: usize) {
        let info = &self.parts.infos[key.part];
        let Some(mesh) = &self.parts.meshes[key.part][key.lod] else { return };
        let gl = &self.gl;
        let stride = size_of::<BrickInstance>();
        // SAFETY: the range is inside the instance buffer, and the program is active.
        unsafe {
            let vector = |name: &str, v: Vec3| gl.uniform_3_f32(program.at(name), v.x, v.y, v.z);
            vector("u_body_min", info.body.0);
            vector("u_body_max", info.body.1);
            gl.uniform_1_f32(program.at("u_stud_top"), info.bounds.1.y);
            gl.bind_vertex_array(Some(mesh.array));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.instance_buffer));
            connect(gl, &INSTANCE, stride, start * stride, true);
            gl.draw_elements_instanced(
                glow::TRIANGLES,
                mesh.index_count,
                glow::UNSIGNED_INT,
                0,
                count as i32,
            );
        }
    }

    /// Draws the opaque or the transparent parts of the groups.
    fn draw_groups(&self, program: &Program, ranges: &Ranges, glass: bool) {
        // SAFETY: plain state calls.
        unsafe { self.gl.use_program(Some(program.id)) };
        for (key, range) in ranges {
            // COL-07: a print on a transparent brick is opaque.
            let part = match (glass, key.glass) {
                (false, false) => 0,
                (true, true) => 1,
                (false, true) if self.parts.infos[key.part].has_fixed_colors => 2,
                _ => continue,
            };
            // SAFETY: as above.
            unsafe { self.gl.uniform_1_i32(program.at("u_part"), part) };
            self.draw_part(program, *key, range.start, range.len());
        }
    }

    // ---- Terrain ----

    /// The offset of a mesh, and the numbers that its shader needs.
    fn place_chunk(&self, program: &Program, chunk: &ChunkMesh, camera: DVec3) {
        let offset = (chunk.origin - camera).as_vec3();
        let cell = chunk.cell;
        // SAFETY: the program is active.
        unsafe {
            self.gl.uniform_3_f32(program.at("u_offset"), offset.x, offset.y, offset.z);
            self.gl.uniform_3_i32(program.at("u_cell"), cell.x, cell.y, cell.z);
        }
    }

    /// The chunks that a volume shows, from near to far.
    fn chunks_in(&self, volume: &ClipVolume, camera: DVec3, reach: f32) -> Vec<(f32, &ChunkMesh)> {
        let mut found: Vec<(f32, &ChunkMesh)> = self
            .chunks
            .values()
            .filter_map(|chunk| {
                let offset = (chunk.origin - camera).as_vec3();
                let (min, max) = (chunk.min + offset, chunk.max + offset);
                let level = Vec3::new(1.0, 0.0, 1.0);
                let shown =
                    volume.shows_box(min, max) && distance_to_box(min * level, max * level) < reach;
                shown.then(|| (distance_to_box(min, max), chunk))
            })
            .collect();
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        found
    }

    fn draw_terrain(&self, chunks: &[(f32, &ChunkMesh)], camera: DVec3, detail: f32, glass: bool) {
        let gl = &self.gl;
        let (blocks, details) = if glass {
            (&self.programs.terrain_glass, &self.programs.detail_glass)
        } else {
            (&self.programs.terrain, &self.programs.detail)
        };
        // SAFETY: plain state calls.
        unsafe {
            gl.use_program(Some(blocks.id));
            gl.uniform_1_f32(blocks.at("u_preview"), 0.0);
        }
        for (_, chunk) in chunks.iter().filter(|(_, chunk)| chunk.has(glass)) {
            self.place_chunk(blocks, chunk, camera);
            chunk.draw_blocks(gl, glass);
        }
        // The way from the base of a stud or a tube into its block (UI-05).
        // SAFETY: the program of the details is active.
        let inside = |y: f32| unsafe { gl.uniform_1_f32(details.at("u_inside"), y) };
        // SAFETY: plain state calls.
        unsafe {
            gl.use_program(Some(details.id));
            gl.uniform_1_f32(details.at("u_preview"), 0.0);
        }
        for (distance, chunk) in chunks.iter().filter(|(_, chunk)| chunk.has(glass)) {
            // VIS-07: after this distance, the block shader shows the studs.
            if *distance > FLAT_STUDS.1 * detail {
                break;
            }
            self.place_chunk(details, chunk, camera);
            let fine = *distance < FINE_STUDS * detail;
            let shape = if fine { StudShape::Fine } else { StudShape::Simple };
            inside(-2.0);
            chunk.draw_studs(gl, &self.shapes, shape, glass);
            inside(5.0);
            chunk.draw_tubes(gl, &self.shapes, glass);
        }
    }

    // ---- Passes ----

    /// VIS-02. VIS-04: transparent bricks and blocks make no shadow.
    fn draw_shadows(&self, plan: &[(usize, Ranges)], camera: DVec3, world: bool, reach: f32) {
        let (gl, programs) = (&self.gl, &self.programs);
        let size = self.shadow_maps.size as i32;
        // SAFETY: all objects belong to this context.
        unsafe {
            gl.viewport(0, 0, size, size);
            gl.enable(glow::DEPTH_TEST);
            gl.enable(glow::CULL_FACE);
            gl.depth_mask(true);
            gl.depth_func(glow::LEQUAL);
            gl.disable(glow::BLEND);
            gl.enable(glow::POLYGON_OFFSET_FILL);
            gl.polygon_offset(1.6, 2.0);
            for (index, ranges) in plan {
                let Some(shadow) = &self.shadows[*index] else { continue };
                let matrix = shadow.cascade.matrix_for(camera);
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.shadow_maps.framebuffers[*index]));
                gl.clear(glow::DEPTH_BUFFER_BIT);
                let start = |program: &Program| {
                    gl.use_program(Some(program.id));
                    let values = matrix.to_cols_array();
                    gl.uniform_matrix_4_f32_slice(program.at("u_light"), false, &values);
                };
                start(&programs.brick_depth);
                self.draw_groups(&programs.brick_depth, ranges, false);
                if !world {
                    continue;
                }
                let chunks = self.chunks_in(&ClipVolume::new(&matrix), camera, reach);
                start(&programs.terrain_depth);
                for (_, chunk) in &chunks {
                    self.place_chunk(&programs.terrain_depth, chunk, camera);
                    chunk.draw_blocks(gl, false);
                }
                // The shadow of a stud is smaller than a pixel of the other maps.
                if *index == 0 {
                    start(&programs.detail_depth);
                    for (_, chunk) in &chunks {
                        self.place_chunk(&programs.detail_depth, chunk, camera);
                        chunk.draw_studs(gl, &self.shapes, StudShape::Simple, false);
                    }
                }
            }
            gl.disable(glow::POLYGON_OFFSET_FILL);
        }
    }

    fn draw_screen(&self) {
        // SAFETY: the shader makes the 3 vertices.
        unsafe {
            self.gl.bind_vertex_array(Some(self.empty));
            self.gl.draw_arrays(glow::TRIANGLES, 0, 3);
        }
    }

    /// VIS-03.
    fn draw_contact(&self, targets: &Targets) {
        let (gl, programs) = (&self.gl, &self.programs);
        let (Some((depth_buffer, depth)), [first, second]) =
            (targets.depth, targets.contact.as_slice())
        else {
            return;
        };
        // SAFETY: all objects belong to this context.
        unsafe {
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(targets.scene));
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(depth_buffer));
            let (w, h) = (targets.width, targets.height);
            gl.blit_framebuffer(0, 0, w, h, 0, 0, w, h, glow::DEPTH_BUFFER_BIT, glow::NEAREST);
            gl.disable(glow::DEPTH_TEST);
            gl.depth_mask(false);
            gl.active_texture(glow::TEXTURE0);

            gl.viewport(0, 0, first.width, first.height);
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(first.framebuffer));
            gl.use_program(Some(programs.contact.id));
            gl.uniform_2_f32(programs.contact.at("u_planes"), NEAR, FAR);
            gl.bind_texture(glow::TEXTURE_2D, Some(depth));
            self.draw_screen();

            gl.use_program(Some(programs.contact_blur.id));
            let step = (1.0 / first.width as f32, 1.0 / first.height as f32);
            for (from, to, x, y) in [(first, second, step.0, 0.0), (second, first, 0.0, step.1)] {
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(to.framebuffer));
                gl.bind_texture(glow::TEXTURE_2D, Some(from.texture));
                gl.uniform_2_f32(programs.contact_blur.at("u_step"), x, y);
                self.draw_screen();
            }

            gl.viewport(0, 0, w, h);
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(targets.scene));
            gl.enable(glow::BLEND);
            gl.blend_func(glow::ZERO, glow::SRC_COLOR);
            gl.use_program(Some(programs.contact_apply.id));
            gl.bind_texture(glow::TEXTURE_2D, Some(first.texture));
            self.draw_screen();
        }
    }

    /// OBJ-03, G-04: the grid at height 0 and the arrow of the front.
    fn draw_floor(&self, frame: &RenderFrame) {
        let (gl, program) = (&self.gl, &self.programs.floor);
        let area = studio_area(frame.world, &self.parts.infos);
        let (min, max) = area.unwrap_or((Vec2::splat(-20.0), Vec2::splat(20.0)));
        let turns = f64::from(frame.world.studio_front());
        let nose = DQuat::from_rotation_y(turns * std::f64::consts::FRAC_PI_2) * DVec3::NEG_Z;
        let nose = Vec2::new(nose.x as f32, nose.z as f32).round();
        let middle = (min + max) / 2.0;
        let start = middle + nose * ((max - min).dot(nose.abs()) / 2.0 + 30.0);
        let offset = (-frame.camera.pos).as_vec3();
        // SAFETY: the shader makes the 4 vertices.
        unsafe {
            gl.use_program(Some(program.id));
            gl.uniform_3_f32(program.at("u_offset"), offset.x, offset.y, offset.z);
            gl.uniform_4_f32(program.at("u_area"), middle.x, middle.y, FLOOR_SIZE, 0.0);
            gl.uniform_4_f32(program.at("u_arrow"), start.x, start.y, nose.x, nose.y);
            gl.disable(glow::CULL_FACE);
            gl.bind_vertex_array(Some(self.empty));
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            gl.enable(glow::CULL_FACE);
        }
    }

    /// TER-09, C-09, G-03.
    fn draw_overlays(&self, camera: DVec3, scale: f32) {
        let (gl, programs) = (&self.gl, &self.programs);
        for overlay in self.overlays.values() {
            if let Some(blocks) = &overlay.blocks {
                for program in [&programs.terrain_glass, &programs.detail_glass] {
                    // SAFETY: plain state calls.
                    unsafe {
                        gl.use_program(Some(program.id));
                        gl.uniform_1_f32(program.at("u_preview"), PREVIEW_OPACITY);
                    }
                    self.place_chunk(program, blocks, camera);
                    for glass in [false, true] {
                        if program.id == programs.terrain_glass.id {
                            blocks.draw_blocks(gl, glass);
                        } else {
                            blocks.draw_studs(gl, &self.shapes, StudShape::Simple, glass);
                        }
                    }
                }
            }
            let offset = (overlay.boxes.origin - camera).as_vec3();
            let ratio = web_sys::window().map_or(1.0, |window| window.device_pixel_ratio()) as f32;
            // SAFETY: the vertex arrays have the buffers of this overlay.
            unsafe {
                let start = |program: &Program| {
                    gl.use_program(Some(program.id));
                    gl.uniform_3_f32(program.at("u_offset"), offset.x, offset.y, offset.z);
                };
                let (faces, face_count) = overlay.boxes.faces;
                if face_count > 0 {
                    start(&programs.overlay_face);
                    gl.enable(glow::POLYGON_OFFSET_FILL);
                    gl.polygon_offset(-1.0, -1.0);
                    gl.bind_vertex_array(Some(faces));
                    gl.draw_arrays(glow::TRIANGLES, 0, face_count);
                    gl.disable(glow::POLYGON_OFFSET_FILL);
                }
                let (lines, line_count) = overlay.boxes.lines;
                if line_count > 0 {
                    start(&programs.overlay_line);
                    let width = (1.5 * ratio.min(2.0) * scale).max(1.0);
                    gl.uniform_1_f32(programs.overlay_line.at("u_width"), width);
                    gl.disable(glow::CULL_FACE);
                    gl.bind_vertex_array(Some(lines));
                    gl.draw_arrays_instanced(glow::TRIANGLE_STRIP, 0, 4, line_count);
                    gl.enable(glow::CULL_FACE);
                }
            }
        }
    }

    /// PRT-02: the ghost. Its instance is at `start` in the instance buffer.
    fn draw_ghost(&self, ghost: &GhostSpec, start: usize) {
        let (gl, program) = (&self.gl, &self.programs.brick_ghost);
        let key = GroupKey { part: ghost.part.0 as usize, lod: 0, glass: false };
        // The part that is behind other bricks shows also: a blocked brick is mostly there.
        let ([r, g, b], hidden) = match ghost.state {
            GhostState::Valid => (GHOST_VALID, 0.18),
            GhostState::Invalid => (GHOST_INVALID, 0.50),
        };
        // SAFETY: the instance is in the buffer.
        unsafe {
            gl.use_program(Some(program.id));
            gl.uniform_1_i32(program.at("u_part"), 0);
            let opacity = |a: f32| gl.uniform_4_f32(program.at("u_ghost"), r, g, b, a);
            opacity(hidden);
            gl.depth_func(glow::GREATER);
            self.draw_part(program, key, start, 1);
            // Only the nearest surface: first the depth, then the color.
            gl.enable(glow::POLYGON_OFFSET_FILL);
            gl.polygon_offset(-1.0, -2.0);
            gl.depth_func(glow::LEQUAL);
            gl.depth_mask(true);
            gl.color_mask(false, false, false, false);
            self.draw_part(program, key, start, 1);
            gl.color_mask(true, true, true, true);
            gl.depth_mask(false);
            opacity(0.82);
            self.draw_part(program, key, start, 1);
            gl.disable(glow::POLYGON_OFFSET_FILL);
        }
    }

    /// The glow, the brightness and sRGB.
    fn draw_result(&self, targets: &Targets) {
        let (gl, programs) = (&self.gl, &self.programs);
        // SAFETY: all objects belong to this context.
        unsafe {
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(targets.scene));
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(targets.light.framebuffer));
            let (w, h) = (targets.width, targets.height);
            gl.blit_framebuffer(0, 0, w, h, 0, 0, w, h, glow::COLOR_BUFFER_BIT, glow::NEAREST);
            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::BLEND);
            gl.active_texture(glow::TEXTURE0);

            gl.use_program(Some(programs.glow_down.id));
            let mut from = &targets.light;
            for (step, to) in targets.glow.iter().enumerate() {
                gl.viewport(0, 0, to.width, to.height);
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(to.framebuffer));
                gl.bind_texture(glow::TEXTURE_2D, Some(from.texture));
                let first = if step == 0 { 1.0 } else { 0.0 };
                gl.uniform_1_f32(programs.glow_down.at("u_first"), first);
                self.draw_screen();
                from = to;
            }
            gl.use_program(Some(programs.glow_up.id));
            gl.enable(glow::BLEND);
            gl.blend_func(glow::ONE, glow::ONE);
            for pair in targets.glow.windows(2).rev() {
                gl.viewport(0, 0, pair[0].width, pair[0].height);
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(pair[0].framebuffer));
                gl.bind_texture(glow::TEXTURE_2D, Some(pair[1].texture));
                self.draw_screen();
            }
            gl.disable(glow::BLEND);

            let screen = &programs.screen;
            gl.viewport(0, 0, self.canvas.width() as i32, self.canvas.height() as i32);
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            gl.use_program(Some(screen.id));
            gl.uniform_1_i32(screen.at("u_glow"), 2);
            let strength = if targets.glow.is_empty() { 0.0 } else { 0.10 };
            gl.uniform_1_f32(screen.at("u_glow_strength"), strength);
            gl.active_texture(glow::TEXTURE2);
            let glow_image = targets.glow.first().unwrap_or(&targets.light);
            gl.bind_texture(glow::TEXTURE_2D, Some(glow_image.texture));
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(targets.light.texture));
            self.draw_screen();
            // The next frame draws into these images again.
            gl.active_texture(glow::TEXTURE2);
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.bind_vertex_array(None);
        }
    }
}

/// True when the browser draws without a graphics card.
fn is_software(gl: &glow::Context) -> bool {
    // SAFETY: the value exists when the browser has the extension.
    let name = unsafe {
        if gl.supported_extensions().contains("WEBGL_debug_renderer_info") {
            gl.get_parameter_string(UNMASKED_RENDERER)
        } else {
            gl.get_parameter_string(glow::RENDERER)
        }
    };
    let name = name.to_lowercase();
    ["swiftshader", "llvmpipe", "software", "basic render"].iter().any(|known| name.contains(known))
}

/// The browser can take the graphics card away, for example after a driver problem. All
/// shapes are then lost. A new load of the page gives them back, and the save module
/// has the world. The result is true from the loss until the new load.
fn reload_after_a_lost_context(canvas: &HtmlCanvasElement) -> Rc<Cell<bool>> {
    let is_lost = Rc::new(Cell::new(false));
    let set_lost = is_lost.clone();
    let lost = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
        // Without this call, the browser does not give the context back.
        event.prevent_default();
        set_lost.set(true);
    });
    let restored = Closure::<dyn FnMut()>::new(|| {
        let Some(window) = web_sys::window() else { return };
        let reload = Closure::once_into_js(|| {
            if let Some(window) = web_sys::window() {
                drop(window.location().reload());
            }
        });
        // The game continues without an image. Wait until the last change is stored (B-06).
        let wait = ((AUTOSAVE_DELAY_SECONDS + 1.5) * 1000.0) as i32;
        let reload = reload.unchecked_ref();
        drop(window.set_timeout_with_callback_and_timeout_and_arguments_0(reload, wait));
    });
    let add = |name: &str, function: &web_sys::js_sys::Function| {
        drop(canvas.add_event_listener_with_callback(name, function));
    };
    add("webglcontextlost", lost.as_ref().unchecked_ref());
    add("webglcontextrestored", restored.as_ref().unchecked_ref());
    // The canvas lives as long as the page.
    lost.forget();
    restored.forget();
    is_lost
}

impl RenderHost for GlRenderer {
    fn set_terrain_chunk(&mut self, chunk: ChunkPos, mesh: Option<TerrainChunkMesh>) {
        if let Some(old) = self.chunks.remove(&chunk) {
            old.delete(&self.gl);
        }
        let data = mesh.as_ref().and_then(chunk_data);
        if let Some(new) = data.and_then(|d| ChunkMesh::new(&self.gl, &self.shapes, &d).ok()) {
            self.chunks.insert(chunk, new);
        }
        self.shadows.iter_mut().flatten().for_each(|shadow| shadow.old = true);
    }

    fn set_ghost(&mut self, ghost: Option<GhostSpec>) {
        self.ghost = ghost;
    }

    fn set_overlay(&mut self, owner: &'static str, overlay: Option<Overlay>) {
        if let Some(old) = self.overlays.remove(owner) {
            old.boxes.delete(&self.gl);
            if let Some(blocks) = old.blocks {
                blocks.delete(&self.gl);
            }
        }
        let Some(overlay) = overlay else { return };
        let blocks = preview_mesh(&overlay.blocks).as_ref().and_then(chunk_data);
        let blocks = blocks.and_then(|d| ChunkMesh::new(&self.gl, &self.shapes, &d).ok());
        if let Ok(boxes) = BoxMesh::new(&self.gl, &box_data(&overlay.boxes)) {
            self.overlays.insert(owner, OverlayMesh { blocks, boxes });
        }
    }

    fn render(&mut self, frame: &RenderFrame) {
        self.quality.frame(frame.dt);
        self.frame_number += 1;
        let changed = self.bricks.sync(frame.world);
        if self.lost.get() || !self.prepare_targets() {
            return;
        }
        let Some(targets) = self.targets.take() else { return };
        if self.parts.meshes.len() != frame.pack.bricks().len() {
            self.parts.infos = part_infos(frame.pack);
            self.parts.meshes.clear();
            self.parts.meshes.resize_with(frame.pack.bricks().len(), Default::default);
        }

        let state = frame.state;
        let world = state.place != Place::Studio;
        let camera = frame.camera.pos;
        let view = View::new(&frame.camera, targets.width as f32 / targets.height as f32);
        let detail = targets.quality.detail;
        let reach = if world { fade_range(state.settings.render_distance).1 } else { FAR };
        if self.shadow_place != world {
            self.shadow_place = world;
            self.shadows = [None; CASCADES];
        }
        if changed {
            self.shadows.iter_mut().flatten().for_each(|shadow| shadow.old = true);
        }
        let plan = self.plan_shadows(camera, view.forward, state.settings.render_distance);

        // Selects the bricks of each pass. All instances go to the graphics card once.
        let mut visible = std::mem::take(&mut self.visible);
        let infos = &self.parts.infos;
        self.bricks.collect(frame.world, infos, state.place, camera, reach, &mut visible);
        self.instances.clear();
        let volume = ClipVolume::new(&view.view_projection);
        self.groups.clear();
        for brick in visible.iter().filter(|b| volume.shows_sphere(b.center, b.radius)) {
            let simple = brick.center.length() - brick.radius > SIMPLE_BRICKS * detail;
            self.groups.add(brick, usize::from(simple));
        }
        let scene = self.groups.pack(&mut self.instances);
        let mut casters = Vec::new();
        for index in plan {
            let Some(shadow) = &self.shadows[index] else { continue };
            let volume = ClipVolume::new(&shadow.cascade.matrix_for(camera));
            self.groups.clear();
            for brick in &visible {
                if !brick.color.is_transparent() && volume.shows_sphere(brick.center, brick.radius)
                {
                    self.groups.add(brick, usize::from(index > 0));
                }
            }
            casters.push((index, self.groups.pack(&mut self.instances)));
        }
        self.visible = visible;
        let ghost = self.ghost.filter(|ghost| (ghost.part.0 as usize) < self.parts.infos.len());
        let ghost_start = self.instances.len();
        if let Some(GhostSpec { part, color, pose, .. }) = ghost {
            let pos = pose.pos.as_dvec3();
            let (at, turn) = pose_from_camera(frame.world, pose.frame, pos, pose.rot, camera);
            self.instances.push(BrickInstance::new(at, turn, color));
            let key = GroupKey { part: part.0 as usize, lod: 0, glass: false };
            self.load_parts(frame, std::iter::once(key));
        }
        self.load_parts(frame, scene.iter().map(|group| group.0));
        self.load_parts(frame, casters.iter().flat_map(|c| &c.1).map(|group| group.0));
        self.write_frame_block(frame, &view, &targets);

        let gl = &self.gl;
        // SAFETY: all objects belong to this context.
        unsafe {
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.instance_buffer));
            let data = bytemuck::cast_slice(&self.instances);
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, data, glow::STREAM_DRAW);
            gl.active_texture(glow::TEXTURE1);
            gl.bind_texture(glow::TEXTURE_2D_ARRAY, None);
        }
        self.draw_shadows(&casters, camera, world, reach);

        // SAFETY: as above.
        unsafe {
            gl.active_texture(glow::TEXTURE1);
            gl.bind_texture(glow::TEXTURE_2D_ARRAY, Some(self.shadow_maps.texture));
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(targets.scene));
            gl.viewport(0, 0, targets.width, targets.height);
            gl.clear_color(0.0, 0.0, 0.0, 1.0);
            gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
            gl.enable(glow::DEPTH_TEST);
            gl.enable(glow::CULL_FACE);
            gl.depth_mask(true);
            gl.depth_func(glow::LEQUAL);
            gl.disable(glow::BLEND);
        }
        let chunks = if world { self.chunks_in(&volume, camera, reach) } else { Vec::new() };
        self.draw_groups(&self.programs.brick, &scene, false);
        self.draw_terrain(&chunks, camera, detail, false);
        // SAFETY: as above.
        unsafe {
            gl.depth_mask(false);
            gl.use_program(Some(self.programs.sky.id));
        }
        self.draw_screen();
        self.draw_contact(&targets);

        // SAFETY: as above. The glass colors have their opacity in them already.
        unsafe {
            gl.enable(glow::DEPTH_TEST);
            gl.enable(glow::BLEND);
            gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
        }
        if !world {
            self.draw_floor(frame);
        }
        self.draw_terrain(&chunks, camera, detail, true);
        self.draw_groups(&self.programs.brick_glass, &scene, true);
        if world {
            self.draw_overlays(camera, targets.quality.scale);
        }
        if let Some(ghost) = &ghost {
            self.draw_ghost(ghost, ghost_start);
        }
        self.draw_result(&targets);
        self.targets = Some(targets);
    }

    fn fps(&self) -> f32 {
        self.quality.fps()
    }
}
