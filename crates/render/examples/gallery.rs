//! A page that shows the look of the game without the other modules: hills, a small
//! house, all colors, glass, a ghost, a preview and the studio. Use it to examine a
//! change of a shader.
//!
//! ```text
//! cargo build --package brick-render --example gallery --target wasm32-unknown-unknown
//! wasm-bindgen --target web --no-typescript --out-dir target/gallery \
//!     target/wasm32-unknown-unknown/debug/examples/gallery.wasm
//! echo '<script type="module">import start from "./gallery.js"; start()</script>' \
//!     > target/gallery/index.html
//! ```
//!
//! Then serve `target/gallery` and open the page. Parts of the address:
//!
//! - `view=` one of the names in [`VIEWS`]
//! - `at=x,y,z,yaw,pitch` a different camera: studs, plates, studs, degrees, degrees
//! - `night`, `seams`, `alternating`, `studio`, `ghost=valid`, `ghost=invalid`, `preview`
//! - `many` 5000 bricks (G-22), `distance=` the render distance, `quality=0` to `5`
//!
//! The page sets `data-frames` and `data-fps` of the `<html>` element.

#[cfg(target_arch = "wasm32")]
mod page {
    use brick_core::camera::CameraPose;
    use brick_core::colors::ColorId;
    use brick_core::glam::{DQuat, DVec3, IVec3, Vec3};
    use brick_core::math::Aabb;
    use brick_core::pack::BrickPack;
    use brick_core::render::{
        GhostSpec, GhostState, Overlay, OverlayBox, RenderFrame, TERRAIN_VERTEX_TILE,
        TERRAIN_VERTEX_UNDERSIDE, TerrainChunkMesh,
    };
    use brick_core::rot::{Axis, Rot};
    use brick_core::snap::SnapPose;
    use brick_core::state::{GameState, Place};
    use brick_core::terrain::{BlockValue, CELL_SIZE, Cell, ChunkPos, cell_stud};
    use brick_core::units::{BRICK, CHUNK_STUDS, PLATE, STUD};
    use brick_core::world::{BrickInit, Frame, World};
    use std::cell::RefCell;
    use std::rc::Rc;
    use wasm_bindgen::JsCast;
    use wasm_bindgen::prelude::Closure;

    /// Name, and the camera as studs, plates, studs, degrees, degrees.
    pub const VIEWS: [(&str, [f64; 5]); 7] = [
        ("house", [12.0, 122.0, 22.0, 26.0, -14.0]),
        ("near", [3.0, 110.0, 6.0, 25.0, -24.0]),
        ("far", [0.0, 190.0, 60.0, 10.0, -14.0]),
        ("glass", [-14.0, 110.0, 2.0, 0.0, -16.0]),
        ("under", [26.0, 98.0, 10.0, -20.0, 22.0]),
        ("sun", [0.0, 125.0, 0.0, -134.0, 25.0]),
        ("studio", [7.0, 34.0, 16.0, 26.0, -28.0]),
    ];

    const GROUND: i32 = 96;

    /// The height of the ground in plates: flat around the start, and hills behind.
    fn height(x: i32, z: i32) -> i32 {
        let (fx, fz) = (f64::from(x), f64::from(z));
        let away = ((fx.hypot(fz) - 30.0) / 60.0).clamp(0.0, 1.0);
        let waves = (fx * 0.031).sin() * (fz * 0.027).cos() * 14.0
            + (fx * 0.013 + 1.0).cos() * (fz * 0.017 + 2.0).sin() * 26.0
            + (fx * 0.11).sin() * (fz * 0.09).sin() * 3.0;
        GROUND + ((waves + 6.0) * away) as i32
    }

    fn block(cell: Cell) -> BlockValue {
        // A roof of terrain on two pillars, to look at undersides.
        let IVec3 { x, y, z } = cell;
        if (22..34).contains(&x) && (-12..0).contains(&z) {
            let roof = (GROUND + 16..GROUND + 19).contains(&y);
            let pillar = !(24..32).contains(&x) && z < -9 && (GROUND..GROUND + 16).contains(&y);
            if roof || pillar {
                return BlockValue::new(ColorId::GRAY, false);
            }
        }
        let depth = height(x, z) - y;
        if depth <= 0 || y < 0 {
            return BlockValue::EMPTY;
        }
        // A pit with spots of glass.
        let pit = (-30..-20).contains(&x) && (-20..-8).contains(&z);
        if pit && depth <= 9 {
            return BlockValue::EMPTY;
        }
        if pit && (x * 7 + z * 3).rem_euclid(11) < 3 {
            return BlockValue::new(ColorId::TRANS_NEON_ORANGE, false);
        }
        // A path of smooth tiles.
        if depth == 1 && (-2..2).contains(&x) && z > -14 {
            return BlockValue::new(ColorId::GRAY, true);
        }
        let color = match depth {
            1..=3 => ColorId::GRASS_GREEN,
            4..=8 => ColorId::BROWN,
            _ => ColorId::GRAY,
        };
        BlockValue::new(color, false)
    }

    fn chunk(pos: ChunkPos) -> TerrainChunkMesh {
        let low = pos.cell(0);
        let origin = low * CELL_SIZE;
        let mut mesh = TerrainChunkMesh { origin: origin.as_dvec3(), ..Default::default() };
        for z in low.z..low.z + CHUNK_STUDS {
            for x in low.x..low.x + CHUNK_STUDS {
                let near = [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)];
                let lowest = near.iter().map(|(a, b)| height(x + a, z + b)).min().unwrap_or(0);
                for y in lowest - 13..height(x, z).max(GROUND + 20) {
                    add_block(&mut mesh, IVec3::new(x, y, z), origin);
                }
            }
        }
        mesh
    }

    fn add_block(mesh: &mut TerrainChunkMesh, cell: Cell, origin: IVec3) {
        let value = block(cell);
        let Some(color) = value.color() else { return };
        for face in Axis::ALL {
            let normal = face.vector();
            let other = block(cell + normal);
            let open = match other.color() {
                None => true,
                Some(other) => other.is_transparent() && !color.is_transparent(),
            };
            if !open {
                continue;
            }
            let axis = face as usize / 2;
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            let first = (mesh.positions.len() / 3) as u32;
            for (a, b) in [(0, 0), (1, 0), (1, 1), (0, 1)] {
                let mut corner = IVec3::ZERO;
                (corner[axis], corner[u], corner[v]) = (normal[axis].max(0), a, b);
                mesh.positions.extend(((cell + corner) * CELL_SIZE - origin).as_vec3().to_array());
                mesh.normals.extend(normal.to_array().map(|n| n as i8));
                mesh.colors.push(color.index());
                mesh.flags.push(match face {
                    Axis::PY if value.is_tile() => TERRAIN_VERTEX_TILE,
                    Axis::NY => TERRAIN_VERTEX_UNDERSIDE,
                    _ => 0,
                });
                mesh.shades.push(0);
            }
            let order = if normal[axis] > 0 { [0, 1, 2, 0, 2, 3] } else { [0, 2, 1, 0, 3, 2] };
            mesh.indices.extend(order.map(|i| first + i));
            if face == Axis::PY && !value.is_tile() {
                mesh.studs.positions.extend((cell_stud(cell) - origin).as_vec3().to_array());
                mesh.studs.colors.push(color.index());
            }
            if face == Axis::NY {
                let below = cell * CELL_SIZE - origin;
                let center = below + IVec3::new(STUD / 2, -4, STUD / 2);
                mesh.tubes.positions.extend(center.as_vec3().to_array());
                mesh.tubes.colors.push(color.index());
            }
        }
    }

    struct Builder<'a> {
        world: &'a mut World,
        pack: &'a BrickPack,
        frame: Frame,
    }

    impl Builder<'_> {
        /// Puts a brick with its lowest corner at a cell. `quarter`: turned by 90 degrees.
        fn put(&mut self, id: &str, color: ColorId, at: [i32; 3], quarter: bool) {
            let Some(part) = self.pack.find(&format!("fixture:{id}")) else { return };
            let size = self.pack.brick(part).size;
            let (mut w, mut d) = (size.width as i32, size.depth as i32);
            if quarter {
                (w, d) = (d, w);
            }
            let [x, y, z] = at;
            let pos = IVec3::new(
                x * STUD + w * STUD / 2,
                y * PLATE + (size.height as i32) * PLATE,
                z * STUD + d * STUD / 2,
            );
            let rot = if quarter { Rot::about(Axis::PY, 1) } else { Rot::IDENTITY };
            let init = BrickInit { part, color, pos, rot, frame: self.frame };
            self.world.add_brick(init).expect("the frame is there");
        }
    }

    fn color(index: i32) -> ColorId {
        ColorId::new(index.rem_euclid(11) as u8).unwrap_or(ColorId::RED)
    }

    fn build(world: &mut World, pack: &BrickPack, many: bool) {
        let mut b = Builder { world, pack, frame: Frame::World };
        // A house: 12 x 8 studs, 6 bricks high, with a door and a glass window.
        for layer in 0..6 {
            let y = GROUND + layer * 3;
            let odd = layer % 2;
            for i in 0..3 {
                b.put("brick-2x4", ColorId::RED, [-10 + i * 4 - odd, y, -20], false);
                let front = [-10 + i * 4 - odd, y, -10];
                if !(i == 1 && layer < 5) {
                    let window = i == 2 && (1..4).contains(&layer);
                    let color = if window { ColorId::TRANS_NEON_ORANGE } else { ColorId::RED };
                    b.put("brick-2x4", color, front, false);
                }
            }
            for i in 0..2 {
                b.put("brick-2x4", color(4), [-10, y, -18 + i * 4], true);
                b.put("brick-2x4", color(4), [0, y, -18 + i * 4], true);
            }
        }
        for x in 0..4 {
            for z in 0..6 {
                let at = [-11 + x * 4, GROUND + 18 + (x + z) % 2, -20 + z * 2];
                b.put("plate-2x4", ColorId::DARK_GRAY, at, false);
            }
        }
        // All colors, as bricks, plates and tiles.
        for i in 0..11 {
            b.put("brick-2x2", color(i), [4 + (i % 6) * 3, GROUND, -8 - i / 6 * 4], false);
            b.put("plate-1x2", color(i + 3), [4 + (i % 6) * 3, GROUND + 3, -8 - i / 6 * 4], false);
            b.put("round-1x1", color(i), [4 + i, GROUND, -3], false);
            b.put("tile-1x2", color(i), [4 + i % 6 * 2, GROUND, -1 + i / 6], false);
        }
        b.put("side-stud-1x1", ColorId::GRAY, [2, GROUND, -4], false);
        b.put("jumper-1x2", ColorId::GRAY, [2, GROUND, -2], false);
        // Glass in front of glass, and a brick behind it.
        for i in 0..3 {
            b.put("brick-2x4", ColorId::TRANS_NEON_ORANGE, [-18, GROUND + i * 3, -6], false);
            b.put("brick-2x2", color(i + 1), [-17 + i, GROUND + i * 3, -9], false);
        }
        b.put("brick-1x2", ColorId::TRANS_NEON_ORANGE, [-13, GROUND, -5], false);
        b.put("round-1x1", ColorId::TRANS_NEON_ORANGE, [-13, GROUND, -3], false);
        b.put("tile-1x2", ColorId::TRANS_NEON_ORANGE, [-13, GROUND + 3, -5], false);
        if many {
            let ids = ["brick-2x4", "brick-2x2", "plate-2x4", "round-1x1", "brick-1x2"];
            for i in 0..5000 {
                let (x, z, y) = (i % 25, i / 25 % 25, i / 625);
                let at = [x * 5 - 62, GROUND + 40 + y * 3, z * 3 - 110];
                b.put(ids[(i * 7 % 5) as usize], color(i * 3), at, false);
            }
        }
        // A spaceship at an angle (C-03), and a build in the studio.
        for spawn in [true, false] {
            let mut b = Builder { world, pack, frame: Frame::Studio };
            for i in 0..5 {
                b.put("plate-2x4", ColorId::GRAY, [-2, 3, -6 + i * 2], false);
                b.put("plate-2x4", color(1), [-6, 4, -2 + i % 3 * 2], false);
                b.put("plate-2x4", color(1), [2, 4, -2 + i % 3 * 2], false);
            }
            b.put("brick-2x2", ColorId::TRANS_NEON_ORANGE, [-1, 4, -5], false);
            b.put("brick-2x4", color(3), [-1, 4, -3], true);
            b.put("round-1x1", ColorId::RED, [-5, 1, 2], false);
            b.put("round-1x1", ColorId::RED, [4, 1, 2], false);
            if spawn {
                let quat = DQuat::from_rotation_y(0.6) * DQuat::from_rotation_x(0.25);
                let at = DVec3::new(-60.0, f64::from((GROUND + 36) * PLATE), -500.0);
                world.spawn_studio(at, quat).expect("the studio has bricks");
            }
        }
    }

    fn param(query: &str, name: &str) -> Option<String> {
        query.trim_start_matches('?').split('&').find_map(|part| {
            let (key, value) = part.split_once('=').unwrap_or((part, ""));
            (key == name).then(|| value.to_string())
        })
    }

    pub fn start() {
        let window = web_sys::window().expect("a window");
        let document = window.document().expect("a document");
        let root = document.document_element().expect("a root element");
        let body = document.query_selector("body").ok().flatten().expect("a body");
        body.set_inner_html(
            "<canvas id=game style='position:fixed;inset:0;width:100%;height:100%'></canvas>",
        );
        let query = window.location().search().unwrap_or_default();
        let has = |name: &str| param(&query, name).is_some();

        let pack = brick_fixtures::fixture_pack();
        let mut world = World::new();
        build(&mut world, &pack, has("many"));
        let mut state = GameState::default();
        state.settings.night_sky = has("night");
        state.settings.block_seams = has("seams");
        state.settings.alternating_colors = has("alternating");
        if let Some(distance) = param(&query, "distance").and_then(|text| text.parse().ok()) {
            state.settings.render_distance = distance;
        }
        let name = param(&query, "view").unwrap_or_else(|| "house".into());
        if has("studio") || name == "studio" {
            state.place = Place::Studio;
        }
        let mut at = VIEWS.iter().find(|view| view.0 == name).unwrap_or(&VIEWS[0]).1;
        for (slot, value) in at.iter_mut().zip(param(&query, "at").unwrap_or_default().split(',')) {
            *slot = value.parse().unwrap_or(*slot);
        }
        let camera = CameraPose {
            pos: DVec3::new(at[0], at[1], at[2]) * CELL_SIZE.as_dvec3(),
            yaw: at[3].to_radians(),
            pitch: at[4].to_radians(),
        };

        let mut render = match brick_render::create_renderer() {
            Ok(render) => render,
            Err(error) => {
                body.set_text_content(Some(&error.to_string()));
                drop(root.set_attribute("data-fatal", &error.to_string()));
                return;
            }
        };
        if state.place != Place::Studio {
            let n = state.settings.render_distance as i32;
            let center = ChunkPos::of_cell((camera.pos / CELL_SIZE.as_dvec3()).as_ivec3());
            for z in -n..=n {
                for x in -n..=n {
                    let near =
                        Vec3::new((x.abs() - 1).max(0) as f32, 0.0, (z.abs() - 1).max(0) as f32);
                    if near.length() < n as f32 {
                        let pos = ChunkPos { x: center.x + x, z: center.z + z };
                        render.set_terrain_chunk(pos, Some(chunk(pos)));
                    }
                }
            }
        }
        if let (Some(text), Some(part)) = (param(&query, "ghost"), pack.find("fixture:brick-2x4")) {
            let valid = text != "invalid";
            let y = GROUND * PLATE + if valid { 2 * BRICK } else { BRICK };
            render.set_ghost(Some(GhostSpec {
                part,
                color: color(1),
                pose: SnapPose {
                    frame: Frame::World,
                    pos: IVec3::new(120, y, -160),
                    rot: Rot::IDENTITY,
                },
                state: if valid { GhostState::Valid } else { GhostState::Invalid },
            }));
        }
        if has("preview") {
            let blocks = (0..60)
                .map(|i| IVec3::new(4 + i % 10, GROUND + i / 30, 1 + i / 10 % 3))
                .map(|cell| (cell, BlockValue::new(color(3), false)))
                .collect();
            let outline = |x: i32, w: i32, rgba| OverlayBox {
                bounds: Aabb::from_ints(
                    IVec3::new(x, GROUND, 1) * CELL_SIZE,
                    IVec3::new(x + w, GROUND + 2, 4) * CELL_SIZE,
                ),
                rgba,
                outline: true,
            };
            let mut boxes = vec![outline(4, 10, [255; 4]), outline(-6, 3, [255, 30, 20, 255])];
            boxes.push(OverlayBox { outline: false, ..outline(-10, 3, [255, 30, 20, 90]) });
            render.set_overlay("gallery", Some(Overlay { blocks, boxes, ..Default::default() }));
        }

        let again = Rc::new(RefCell::new(None::<Closure<dyn FnMut(f64)>>));
        let next = again.clone();
        let (mut last, mut frames) = (0.0, 0);
        let request = move |window: &web_sys::Window| {
            if let Some(callback) = next.borrow().as_ref() {
                drop(window.request_animation_frame(callback.as_ref().unchecked_ref()));
            }
        };
        let request_next = request.clone();
        let same_window = window.clone();
        *again.borrow_mut() = Some(Closure::new(move |now: f64| {
            let dt = if last == 0.0 { 0.0 } else { (now - last) / 1000.0 };
            last = now;
            render.render(&RenderFrame { world: &world, pack: &pack, state: &state, camera, dt });
            frames += 1;
            drop(root.set_attribute("data-frames", &frames.to_string()));
            drop(root.set_attribute("data-fps", &render.fps().to_string()));
            request_next(&same_window);
        }));
        request(&window);
    }
}

fn main() {
    #[cfg(target_arch = "wasm32")]
    page::start();
    #[cfg(not(target_arch = "wasm32"))]
    eprintln!("The gallery runs in the browser. See the comment at the top of this file.");
}
