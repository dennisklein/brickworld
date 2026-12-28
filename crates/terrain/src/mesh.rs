//! The mesh of a chunk: large faces, studs, and the hollow undersides.
//!
//! The work has three steps:
//!
//! 1. Each row of blocks along X becomes the bits of one 64-bit number, only for the
//!    heights at which the chunk has a surface. The row contains one cell of the
//!    chunks on the two sides.
//! 2. A shift and an AND give the visible faces of a full row at one time.
//! 3. Faces with equal content in one plane become one large rectangle.
//!
//! An underside looks like the underside of a real plate (WLD-08): a rim along the
//! outside, a ceiling [`RECESS`] above it, and tubes between four blocks.

use crate::blocks::Blocks;
use crate::generate::{Generator, SPOT_MAX_HEIGHT, TILE_WIDTH};
use brick_core::glam::IVec3;
use brick_core::render::{TERRAIN_VERTEX_TILE, TERRAIN_VERTEX_UNDERSIDE};
use brick_core::render::{TerrainChunkMesh, TerrainInstances};
use brick_core::rot::Axis;
use brick_core::terrain::{BlockValue, CELL_SIZE, Cell, ChunkPos, cell_index_in_chunk, cell_stud};
use brick_core::units::{CHUNK_STUDS, HALF_STUD, PLATE, STUD, WORLD_HEIGHT_PLATES};

/// The width of the rim below an outer edge, in LDU. With two rims, the space below a
/// single block is as wide as a stud.
const RIM: i32 = 4;
/// The height of the space below a block, in LDU.
const RECESS: i32 = 4;
/// A merged face is this much larger on each side, in LDU. Without it, one pixel of the
/// sky can show where the corner of one face is on the edge of a different face.
const OVERLAP: f32 = 0.05;

const N: i32 = CHUNK_STUDS;
/// The bits of the cells of the chunk itself in a row. Bit 0 and bit 33 are neighbors.
const INNER: u64 = ((1 << N) - 1) << 1;
const ALL: u64 = (1 << TILE_WIDTH) - 1;

/// One row of blocks. Bit x + 1 is the block with the local coordinate x.
#[derive(Clone, Copy, Default)]
struct Row {
    solid: u64,
    /// The transparent blocks of `solid`.
    glass: u64,
}

impl Row {
    /// The blocks whose face to the blocks of `other` is visible: a face to an empty
    /// cell, and a face of an opaque block to a transparent block.
    fn faces_to(self, other: Row) -> u64 {
        self.solid & !other.solid | self.solid & !self.glass & other.glass
    }

    fn set(&mut self, bit: u64, value: BlockValue) {
        self.solid &= !bit;
        self.glass &= !bit;
        if let Some(color) = value.color() {
            self.solid |= bit;
            if color.is_transparent() {
                self.glass |= bit;
            }
        }
    }
}

/// Makes meshes. It keeps its memory, so many meshes need few allocations.
#[derive(Default)]
pub struct Mesher {
    rows: Vec<Row>,
    /// Changed cells near the chunk: local x, y and local z, and the new content.
    changes: Vec<(IVec3, BlockValue)>,
    /// The faces of one direction. One number for each row of each plane.
    planes: Vec<u32>,
}

impl Mesher {
    /// The mesh of a chunk. Its heights must be in memory. The blocks of the box
    /// `hidden` do not show (C-09).
    pub fn mesh(
        &mut self,
        blocks: &Blocks,
        chunk: ChunkPos,
        hidden: Option<(Cell, Cell)>,
    ) -> TerrainChunkMesh {
        let corner = chunk.cell(0);
        let heights = &**blocks.heights.get(&chunk).expect("the chunk is in memory");
        self.find_changes(blocks, chunk);
        let hidden = hidden.and_then(|(min, max)| {
            let min = (min - corner).max(IVec3::new(-1, 0, -1));
            let max = (max - corner).min(IVec3::new(N, WORLD_HEIGHT_PLATES - 1, N));
            min.cmple(max).all().then_some((min, max))
        });

        // The heights at which the chunk has a surface. All cells below are full. A deep
        // spot is transparent, so the blocks below a spot in a hole are visible.
        let ground = heights.iter().fold((i16::MAX, 0), |(a, b), &h| (a.min(h), b.max(h)));
        let (mut low, mut high) = (i32::from(ground.0) - 1, i32::from(ground.1) - 1);
        let changed = self.changes.iter().map(|(cell, _)| cell.y);
        for y in changed.chain(hidden.iter().map(|(min, _)| min.y)) {
            low = low.min(y - 1 - SPOT_MAX_HEIGHT);
            high = high.max(y);
        }
        let low = low.max(0);

        // Rows from low - 1 to high + 1.
        let layers = (high - low + 3) as usize;
        self.rows.clear();
        self.rows.resize(layers * TILE_WIDTH, Row::default());
        let row_of = |y: i32, z: i32| (y - low + 1) as usize * TILE_WIDTH + (z + 1) as usize;
        for z in -1..=N {
            for x in 0..TILE_WIDTH {
                let height = i32::from(heights[(z + 1) as usize * TILE_WIDTH + x]);
                // This bit is in all rows below the top row of the column.
                self.rows[row_of(height - 1, z)].solid |= 1 << x;
            }
            for y in (low - 1..high).rev() {
                self.rows[row_of(y, z)].solid |= self.rows[row_of(y + 1, z)].solid;
            }
        }
        let generator = &blocks.generator;
        let spot_top = Generator::spot_top(ground.1.into()).min(high);
        let (min, max) = (IVec3::new(-1, low, -1), IVec3::new(N, spot_top, N));
        for cell in generator.spots_between(corner + min, corner + max) {
            let cell = cell - corner;
            let height = heights[(cell.z + 1) as usize * TILE_WIDTH + (cell.x + 1) as usize];
            if cell.y <= Generator::spot_top(height.into()) {
                self.rows[row_of(cell.y, cell.z)].glass |= 1 << (cell.x + 1);
            }
        }
        for &(cell, value) in &self.changes {
            self.rows[row_of(cell.y, cell.z)].set(1 << (cell.x + 1), value);
        }
        if let Some((min, max)) = hidden {
            let bits = (min.x..=max.x).fold(0, |bits, x| bits | 1u64 << (x + 1));
            for y in min.y..=max.y.min(high) {
                for z in min.z..=max.z {
                    let row = &mut self.rows[row_of(y, z)];
                    row.solid &= !bits;
                    row.glass &= !bits;
                }
            }
        }

        let changed = blocks.changed(chunk);
        let value = |cell: IVec3| {
            let index = cell_index_in_chunk(cell);
            changed.and_then(|cells| cells.get(index)).unwrap_or_else(|| {
                let height = heights[(cell.z + 1) as usize * TILE_WIDTH + (cell.x + 1) as usize];
                generator.block(corner + cell, height.into())
            })
        };
        // Seams and tiles matter only on the top, so all other faces merge by color.
        let color = |cell: IVec3| value(cell).0 & 0x0F;
        let origin = corner * CELL_SIZE;
        let mut out = Builder {
            mesh: TerrainChunkMesh { origin: origin.as_dvec3(), ..Default::default() },
            transparent: Vec::new(),
        };
        let rows = &self.rows;
        let planes = &mut self.planes;
        let count = (high - low + 1) as usize;
        let layer = |i: usize| low + i as i32;

        // Tops and studs.
        fill(planes, count, N as usize, |i, z| {
            let at = row_of(layer(i), z as i32);
            inner(rows[at].faces_to(rows[at + TILE_WIDTH]))
        });
        for (i, plane) in planes.chunks_mut(N as usize).enumerate() {
            let y = layer(i);
            for (z, &bits) in plane.iter().enumerate() {
                let z = z as i32;
                let covered = rows[row_of(y + 1, z)].solid;
                for x in bits_of(bits & !inner(covered)) {
                    let cell = IVec3::new(x, y, z);
                    let value = value(cell);
                    if !value.is_tile() {
                        add_instance(&mut out.mesh.studs, cell_stud(cell), value.0 & 0x0F);
                    }
                }
            }
            merge(
                plane,
                |x, z| value(IVec3::new(x, y, z)).0,
                |x, z, w, d, byte| {
                    let flags = if BlockValue(byte).is_tile() { TERRAIN_VERTEX_TILE } else { 0 };
                    let min = IVec3::new(x, y + 1, z);
                    out.cells(Axis::PY, min, min + IVec3::new(w, 0, d), 0, byte & 0x0F, flags);
                },
            );
        }

        // The four sides. A plane has one row for each layer.
        for (axis, next) in [(Axis::PZ, 1), (Axis::NZ, -1)] {
            fill(planes, N as usize, count, |z, i| {
                let at = row_of(layer(i), z as i32);
                inner(rows[at].faces_to(rows[(at as i32 + next) as usize]))
            });
            for (z, plane) in planes.chunks_mut(count).enumerate() {
                let z = z as i32;
                merge(
                    plane,
                    |x, i| color(IVec3::new(x, low + i, z)),
                    |x, i, w, h, color| {
                        let min = IVec3::new(x, low + i, z + i32::from(next > 0));
                        out.cells(axis, min, min + IVec3::new(w, h, 0), 0, color, 0);
                    },
                );
            }
        }
        for axis in [Axis::PX, Axis::NX] {
            let positive = axis == Axis::PX;
            fill(planes, N as usize, count, |_, _| 0);
            for i in 0..count {
                for z in 0..N {
                    let row = rows[row_of(layer(i), z)];
                    let beside = |bits: u64| if positive { bits >> 1 } else { bits << 1 };
                    let next = Row { solid: beside(row.solid), glass: beside(row.glass) };
                    for x in bits_of(inner(row.faces_to(next))) {
                        planes[x as usize * count + i] |= 1 << z;
                    }
                }
            }
            for (x, plane) in planes.chunks_mut(count).enumerate() {
                let x = x as i32;
                merge(
                    plane,
                    |z, i| color(IVec3::new(x, low + i, z)),
                    |z, i, d, h, color| {
                        let min = IVec3::new(x + i32::from(positive), low + i, z);
                        out.cells(axis, min, min + IVec3::new(0, h, d), 0, color, 0);
                    },
                );
            }
        }

        // Undersides. The blocks above an empty cell are hollow (WLD-08). A face to a
        // transparent block below it is flat.
        let hollow = |y: i32, z: i32| {
            let at = row_of(y, z);
            if y > 0 { rows[at].solid & !rows[at - TILE_WIDTH].solid } else { 0 }
        };
        fill(planes, count, N as usize, |i, z| {
            let (y, z) = (layer(i), z as i32);
            let at = row_of(y, z);
            let faces = if y > 0 { rows[at].faces_to(rows[at - TILE_WIDTH]) } else { 0 };
            inner(faces & !hollow(y, z))
        });
        for (i, plane) in planes.chunks_mut(N as usize).enumerate() {
            let y = layer(i);
            merge(
                plane,
                |x, z| color(IVec3::new(x, y, z)),
                |x, z, w, d, color| {
                    let min = IVec3::new(x, y, z);
                    out.cells(Axis::NY, min, min + IVec3::new(w, 0, d), 0, color, 0);
                },
            );
        }
        fill(planes, count, N as usize, |i, z| inner(hollow(layer(i), z as i32)));
        for (i, plane) in planes.chunks_mut(N as usize).enumerate() {
            let y = layer(i);
            for (z, &bits) in plane.iter().enumerate() {
                let z = z as i32;
                if bits == 0 {
                    continue;
                }
                let around = [hollow(y, z - 1), hollow(y, z), hollow(y, z + 1)];
                for x in bits_of(bits) {
                    let cell = IVec3::new(x, y, z);
                    let color = color(cell);
                    let near = around.map(|row| (row >> x) as u8 & 7);
                    if near != [7; 3] {
                        out.rim(cell, near, color);
                    }
                    if (near[1] & near[2]) >> 1 == 3 {
                        let base = (cell + IVec3::new(1, 0, 1)) * CELL_SIZE;
                        add_instance(&mut out.mesh.tubes, base, color);
                    }
                }
            }
            merge(
                plane,
                |x, z| color(IVec3::new(x, y, z)),
                |x, z, w, d, color| {
                    let min = IVec3::new(x, y, z);
                    let max = min + IVec3::new(w, 0, d);
                    out.cells(Axis::NY, min, max, RECESS, color, TERRAIN_VERTEX_UNDERSIDE);
                },
            );
        }
        // The bottom of the world is flat, because bricks cannot go below it (G-17).
        fill(planes, 1, N as usize, |_, z| {
            if low == 0 { inner(rows[row_of(0, z as i32)].solid) } else { inner(ALL) }
        });
        merge(
            planes,
            |x, z| color(IVec3::new(x, 0, z)),
            |x, z, w, d, color| {
                let (min, max) = (IVec3::new(x, 0, z), IVec3::new(x + w, 0, z + d));
                out.cells(Axis::NY, min, max, 0, color, TERRAIN_VERTEX_UNDERSIDE);
            },
        );
        out.finish()
    }

    /// Collects the changed cells of the chunk and of the cells that touch it.
    fn find_changes(&mut self, blocks: &Blocks, chunk: ChunkPos) {
        self.changes.clear();
        for dz in -1..=1 {
            for dx in -1..=1 {
                let near = ChunkPos { x: chunk.x + dx, z: chunk.z + dz };
                let Some(cells) = blocks.changed(near) else { continue };
                if (dx, dz) == (0, 0) {
                    let own = ChunkPos { x: 0, z: 0 };
                    self.changes.extend(cells.iter().map(|(i, value)| (own.cell(i), value)));
                    continue;
                }
                // Only the cells along the border.
                let span = |d: i32| match d {
                    -1 => N - 1..N,
                    0 => 0..N,
                    _ => 0..1,
                };
                for start in cells.section_starts() {
                    for y in start..start + crate::blocks::SECTION_PLATES {
                        for z in span(dz) {
                            for x in span(dx) {
                                let cell = IVec3::new(x, y, z);
                                if let Some(value) = cells.get(cell_index_in_chunk(cell)) {
                                    let local = cell + IVec3::new(dx * N, 0, dz * N);
                                    self.changes.push((local, value));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The bits of the chunk itself, without the neighbors.
fn inner(row: u64) -> u32 {
    ((row & INNER) >> 1) as u32
}

/// The numbers of the bits that are set, in rising order.
fn bits_of(mut bits: u32) -> impl Iterator<Item = i32> {
    std::iter::from_fn(move || {
        (bits != 0).then(|| {
            let bit = bits.trailing_zeros() as i32;
            bits &= bits - 1;
            bit
        })
    })
}

/// Fills `planes` with `count` planes of `rows` rows.
fn fill(planes: &mut Vec<u32>, count: usize, rows: usize, row: impl Fn(usize, usize) -> u32) {
    planes.clear();
    planes.extend(
        (0..count).flat_map(|plane| (0..rows).map(move |i| (plane, i))).map(|(p, i)| row(p, i)),
    );
}

/// Divides the faces of one plane into rectangles with equal content, and clears the
/// plane. `emit` gets u, v, the width along u, the height along v and the content.
fn merge(
    plane: &mut [u32],
    content: impl Fn(i32, i32) -> u8,
    mut emit: impl FnMut(i32, i32, i32, i32, u8),
) {
    for v in 0..plane.len() {
        while plane[v] != 0 {
            let u = plane[v].trailing_zeros() as i32;
            let value = content(u, v as i32);
            let mut width = 1;
            while u + width < N
                && plane[v] >> (u + width) & 1 != 0
                && content(u + width, v as i32) == value
            {
                width += 1;
            }
            let bits = (((1u64 << width) - 1) as u32) << u;
            plane[v] &= !bits;
            let mut end = v + 1;
            while end < plane.len()
                && plane[end] & bits == bits
                && (u..u + width).all(|u| content(u, end as i32) == value)
            {
                plane[end] &= !bits;
                end += 1;
            }
            emit(u, v as i32, width, (end - v) as i32, value);
        }
    }
}

fn add_instance(list: &mut TerrainInstances, at: IVec3, color_code: u8) {
    list.positions.extend(at.as_vec3().to_array());
    list.colors.push(color_code - 1);
}

/// Collects the faces. A `color_code` is the color index + 1, as in a [`BlockValue`].
struct Builder {
    mesh: TerrainChunkMesh,
    /// The triangles of transparent blocks. They come after all other triangles.
    transparent: Vec<u32>,
}

impl Builder {
    /// A face from the cell corner `min` to the cell corner `max`, moved up by `raise`.
    fn cells(&mut self, axis: Axis, min: IVec3, max: IVec3, raise: i32, color: u8, flags: u8) {
        let up = IVec3::Y * raise;
        self.face(axis, min * CELL_SIZE + up, max * CELL_SIZE + up, OVERLAP, color, flags);
    }

    /// A face in LDU. `min` and `max` are equal along the axis.
    fn face(&mut self, axis: Axis, min: IVec3, max: IVec3, larger: f32, color: u8, flags: u8) {
        let normal = axis.vector();
        let across = if normal.x != 0 {
            0
        } else if normal.y != 0 {
            1
        } else {
            2
        };
        let (u, v) = ((across + 1) % 3, (across + 2) % 3);
        let (min, max) = (min.as_vec3(), max.as_vec3());
        let first = (self.mesh.positions.len() / 3) as u32;
        let (low, high) = ((min[u] - larger, min[v] - larger), (max[u] + larger, max[v] + larger));
        for (a, b) in [(low.0, low.1), (high.0, low.1), (high.0, high.1), (low.0, high.1)] {
            let mut point = min;
            (point[u], point[v]) = (a, b);
            self.mesh.positions.extend(point.to_array());
            self.mesh.normals.extend([normal.x as i8, normal.y as i8, normal.z as i8]);
            self.mesh.colors.push(color - 1);
            self.mesh.flags.push(flags);
            self.mesh.shades.push(0);
        }
        let forward = normal[across] > 0;
        let order = if forward { [0, 1, 2, 0, 2, 3] } else { [0, 2, 1, 0, 3, 2] };
        let glass = BlockValue(color).color().is_some_and(|color| color.is_transparent());
        let list = if glass { &mut self.transparent } else { &mut self.mesh.indices };
        list.extend(order.map(|i| first + i));
    }

    /// The rim below one hollow block. `near` tells which of the 3 x 3 blocks around it
    /// are hollow at the same height: one number for each z, with one bit for each x.
    ///
    /// The underside has 3 x 3 parts: 4 corners, 4 edges and the center. An edge has a
    /// rim if the block on that side is not hollow, and a corner has one if one of the
    /// three blocks around it is not hollow.
    fn rim(&mut self, cell: IVec3, near: [u8; 3], color: u8) {
        let is_hollow = |dx: i32, dz: i32| near[(dz + 1) as usize] >> (dx + 1) & 1 != 0;
        let is_rim =
            |dx: i32, dz: i32| !(is_hollow(dx, 0) && is_hollow(0, dz) && is_hollow(dx, dz));
        let base = cell * CELL_SIZE;
        let span = |d: i32| match d {
            -1 => (0, RIM),
            0 => (RIM, STUD - RIM),
            _ => (STUD - RIM, STUD),
        };
        for dz in -1..=1 {
            for dx in -1..=1 {
                if !is_rim(dx, dz) {
                    continue;
                }
                let ((x0, x1), (z0, z1)) = (span(dx), span(dz));
                let (min, max) = (base + IVec3::new(x0, 0, z0), base + IVec3::new(x1, 0, z1));
                self.face(Axis::NY, min, max, 0.0, color, TERRAIN_VERTEX_UNDERSIDE);
                // Walls to the parts of this block without a rim.
                for side in [Axis::PX, Axis::NX, Axis::PZ, Axis::NZ] {
                    let step = side.vector();
                    let (tx, tz) = (dx + step.x, dz + step.z);
                    if tx.abs() > 1 || tz.abs() > 1 || is_rim(tx, tz) {
                        continue;
                    }
                    let (mut from, mut to) = (min, max + IVec3::Y * RECESS);
                    match side {
                        Axis::PX => from.x = to.x,
                        Axis::NX => to.x = from.x,
                        Axis::PZ => from.z = to.z,
                        _ => to.z = from.z,
                    }
                    self.face(side, from, to, 0.0, color, TERRAIN_VERTEX_UNDERSIDE);
                }
            }
        }
    }

    fn finish(mut self) -> TerrainChunkMesh {
        self.mesh.indices.append(&mut self.transparent);
        self.mesh
    }
}

const _: () = assert!(STUD == 2 * HALF_STUD && RECESS < PLATE);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::cells_between;
    use crate::generate::mix;
    use brick_core::colors::ColorId;
    use brick_core::terrain::{BlockEdit, cell_in_world};
    use std::collections::BTreeMap;

    const RED: BlockValue = BlockValue::new(ColorId::RED, false);
    const TILE: BlockValue = BlockValue::new(ColorId::GRAY, true);
    const GLASS: BlockValue = BlockValue::new(ColorId::TRANS_NEON_ORANGE, false);

    /// A world with this chunk in memory. The start area has a flat ground.
    fn world(chunk: ChunkPos, edits: &[(IVec3, BlockValue)]) -> Blocks {
        let mut blocks = Blocks::new(11);
        blocks.heights.insert(chunk, Box::new(blocks.generator.heights(chunk)));
        let edits: Vec<_> = edits.iter().map(|&(cell, value)| BlockEdit { cell, value }).collect();
        blocks.set(&edits);
        blocks
    }

    /// One face of a mesh, in LDU relative to the chunk: the two corners, without the
    /// overlap.
    struct Face {
        normal: IVec3,
        min: IVec3,
        max: IVec3,
        color: u8,
        flags: u8,
    }

    fn faces(mesh: &TerrainChunkMesh) -> Vec<Face> {
        let vertices = mesh.colors.len();
        assert_eq!(mesh.positions.len(), 3 * vertices);
        assert_eq!(mesh.normals.len(), 3 * vertices);
        assert_eq!((mesh.flags.len(), mesh.shades.len()), (vertices, vertices));
        let point = |i: usize| {
            IVec3::from_array([0, 1, 2].map(|k| mesh.positions[3 * i + k].round() as i32))
        };
        let faces: Vec<Face> = (0..vertices / 4)
            .map(|face| {
                let corners = [0, 1, 2, 3].map(|i| point(face * 4 + i));
                let normal = [0, 1, 2].map(|k| i32::from(mesh.normals[face * 12 + k]));
                Face {
                    normal: IVec3::from_array(normal),
                    min: corners.into_iter().reduce(IVec3::min).unwrap(),
                    max: corners.into_iter().reduce(IVec3::max).unwrap(),
                    color: mesh.colors[face * 4],
                    flags: mesh.flags[face * 4],
                }
            })
            .collect();
        // Each face has two triangles that turn counter-clockwise around the normal.
        assert_eq!(mesh.indices.len(), 6 * faces.len());
        for triangle in mesh.indices.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|i| point(triangle[i] as usize));
            assert!((b - a).cross(c - a).dot(faces[triangle[0] as usize / 4].normal) > 0);
        }
        faces
    }

    /// The visible sides of single blocks that a mesh shows: cell, normal, color and
    /// tile bit. A hollow underside counts as one side. No side may show two times.
    fn sides(mesh: &TerrainChunkMesh) -> BTreeMap<([i32; 3], [i32; 3]), (u8, bool)> {
        let mut sides = BTreeMap::new();
        for face in faces(mesh) {
            let ceiling = face.normal == IVec3::NEG_Y && face.min.y.rem_euclid(PLATE) == RECESS;
            let raise = IVec3::Y * if ceiling { RECESS } else { 0 };
            let is_rim = face.flags & TERRAIN_VERTEX_UNDERSIDE != 0 && !ceiling && face.min.y > 0;
            if is_rim {
                continue;
            }
            // The cells behind the face.
            let behind = face.normal.max(IVec3::ZERO);
            let min = (face.min - raise) / CELL_SIZE - behind;
            let max = (face.max - raise) / CELL_SIZE - behind;
            let last = max - (IVec3::ONE - face.normal.abs());
            for cell in cells_between(min, last) {
                let side = (face.color, face.flags & TERRAIN_VERTEX_TILE != 0);
                let key = (cell.to_array(), face.normal.to_array());
                assert_eq!(sides.insert(key, side), None, "two faces at {key:?}");
            }
        }
        sides
    }

    /// The same data from a look at each block.
    fn expected_sides(
        blocks: &Blocks,
        chunk: ChunkPos,
        hidden: Option<(Cell, Cell)>,
        top: i32,
    ) -> BTreeMap<([i32; 3], [i32; 3]), (u8, bool)> {
        let reader = blocks.reader();
        let block = |cell: Cell| {
            let is_hidden = hidden.is_some_and(|(a, b)| cell.cmpge(a).all() && cell.cmple(b).all());
            if is_hidden { BlockValue::EMPTY } else { reader.block(cell) }
        };
        let glass = |value: BlockValue| value.color().is_some_and(|color| color.is_transparent());
        let corner = chunk.cell(0);
        let mut sides = BTreeMap::new();
        for local in cells_between(IVec3::ZERO, IVec3::new(N - 1, top, N - 1)) {
            let value = block(corner + local);
            let Some(color) = value.color() else { continue };
            for side in Axis::ALL {
                let next = block(corner + local + side.vector());
                if next.is_empty() || (glass(next) && !glass(value)) {
                    let key = (local.to_array(), side.vector().to_array());
                    sides.insert(key, (color.index(), side == Axis::PY && value.is_tile()));
                }
            }
        }
        sides
    }

    #[test]
    fn a_mesh_shows_exactly_the_visible_sides_of_all_blocks() {
        // Random blocks and holes in the hills, also in the cells beside the chunk, a
        // shaft through the deep spots, a tower and holes in the bottom of the world.
        let chunk = ChunkPos { x: 11, z: -9 };
        let corner = chunk.cell(0);
        let ground = Generator::new(11).height(corner.x + 16, corner.z + 16);
        let values = [BlockValue::EMPTY, BlockValue::EMPTY, RED, TILE, GLASS];
        let mut edits = Vec::new();
        for i in 0..4000 {
            let random = mix(i);
            let part = |shift: u32, count: u64| ((random >> shift) % count) as i32;
            let cell =
                corner + IVec3::new(part(0, 34) - 1, ground - 8 + part(12, 16), part(24, 34) - 1);
            edits.push((cell, values[part(40, 5) as usize]));
        }
        let shaft = cells_between(IVec3::new(0, 1, 0), IVec3::new(17, ground, 17));
        edits.extend(shaft.map(|cell| (corner + cell, BlockValue::EMPTY)));
        edits.push((corner + IVec3::new(5, 300, 31), RED));
        edits.push((corner + IVec3::new(20, 0, 20), BlockValue::EMPTY));
        edits.push((corner + IVec3::new(21, 0, 20), GLASS));
        let blocks = world(chunk, &edits);

        let box_in_ground = (corner + IVec3::new(24, 30, -5), corner + IVec3::new(50, ground, 9));
        for hidden in [None, Some(box_in_ground)] {
            let mesh = Mesher::default().mesh(&blocks, chunk, hidden);
            let (found, expected) = (sides(&mesh), expected_sides(&blocks, chunk, hidden, 305));
            for (key, side) in &expected {
                assert_eq!(found.get(key), Some(side), "{key:?}");
            }
            assert_eq!(found.len(), expected.len());
        }
        // Without changes also, and with few faces.
        let blocks = world(chunk, &[]);
        let mesh = Mesher::default().mesh(&blocks, chunk, None);
        assert_eq!(sides(&mesh), expected_sides(&blocks, chunk, None, 270));
        assert!(mesh.indices.len() / 6 < 1200, "{}", mesh.indices.len() / 6);
    }

    #[test]
    fn col_02_the_triangles_of_transparent_blocks_come_last() {
        let chunk = ChunkPos { x: 0, z: 0 };
        let top = IVec3::new(4, 96, 4);
        let blocks = world(chunk, &[(top, GLASS), (top + IVec3::X, RED)]);
        let mesh = Mesher::default().mesh(&blocks, chunk, None);
        let glass = ColorId::TRANS_NEON_ORANGE.index();
        let is_glass: Vec<bool> =
            mesh.indices.iter().map(|&i| mesh.colors[i as usize] == glass).collect();
        assert!(is_glass.is_sorted());
        // Top and three sides. The red block and the ground show behind the glass.
        assert_eq!(is_glass.iter().filter(|glass| **glass).count(), 4 * 6);
        assert!(!mesh.studs.positions.is_empty());
    }

    #[test]
    fn wld_06_wld_07_each_open_block_has_a_stud_and_a_tile_has_none() {
        let chunk = ChunkPos { x: 0, z: 0 };
        let edits = [
            (IVec3::new(4, 95, 4), TILE),
            (IVec3::new(6, 96, 6), RED),
            (IVec3::new(9, 96, 9), TILE),
            // The block of the next chunk does not show here.
            (IVec3::new(32, 96, 9), RED),
        ];
        let mesh = Mesher::default().mesh(&world(chunk, &edits), chunk, None);
        // 1024 columns. Two have a tile on top, and one has a red stud.
        assert_eq!(mesh.studs.colors.len(), 1022);
        assert_eq!(mesh.studs.positions.len(), 3 * 1022);
        let red = mesh.studs.colors.iter().position(|&color| color == ColorId::RED.index());
        assert_eq!(mesh.studs.positions[3 * red.unwrap()..][..3], [130.0, 776.0, 130.0]);
        let tiles = faces(&mesh).iter().filter(|face| face.flags == TERRAIN_VERTEX_TILE).count();
        assert_eq!(tiles, 2);
        assert_eq!(mesh.origin, brick_core::glam::DVec3::ZERO);
    }

    #[test]
    fn wld_08_undersides_have_a_rim_a_ceiling_and_tubes_between_four_blocks() {
        let chunk = ChunkPos { x: 0, z: 0 };
        // A roof of 3 x 2 blocks in the air.
        let roof = cells_between(IVec3::new(5, 110, 5), IVec3::new(7, 110, 6));
        let edits: Vec<_> = roof.map(|cell| (cell, RED)).collect();
        let mesh = Mesher::default().mesh(&world(chunk, &edits), chunk, None);
        assert_eq!(mesh.tubes.positions, [120.0, 880.0, 120.0, 140.0, 880.0, 120.0]);
        assert_eq!(mesh.tubes.colors, [ColorId::RED.index(); 2]);

        let below: Vec<Face> = faces(&mesh)
            .into_iter()
            .filter(|face| face.flags == TERRAIN_VERTEX_UNDERSIDE && face.min.y >= 880)
            .collect();
        let area = |face: &Face| {
            let size = face.max - face.min;
            size.x * size.z
        };
        // The rim goes along the outside: the full area without the space in it.
        let rim: i32 = below.iter().filter(|f| f.max.y == 880).map(area).sum();
        assert_eq!(rim, 60 * 40 - 52 * 32);
        let ceiling: Vec<_> = below.iter().filter(|face| face.min.y == 880 + RECESS).collect();
        assert_eq!((ceiling.len(), area(ceiling[0])), (1, 60 * 40));
        // The walls around the space.
        let walls: i32 = below
            .iter()
            .filter(|face| face.normal.y == 0)
            .map(|face| (face.max - face.min).element_sum() - RECESS)
            .sum();
        assert_eq!(walls, 2 * (52 + 32));

        // In a layer with a hole, the four corners of the hole have a post.
        let ring = cells_between(IVec3::new(5, 110, 5), IVec3::new(9, 110, 9));
        let edits: Vec<_> =
            ring.filter(|cell| *cell != IVec3::new(7, 110, 7)).map(|cell| (cell, RED)).collect();
        let mesh = Mesher::default().mesh(&world(chunk, &edits), chunk, None);
        assert_eq!(mesh.tubes.colors.len(), 16 - 4);
        let rim: i32 = faces(&mesh)
            .iter()
            .filter(|f| f.flags == TERRAIN_VERTEX_UNDERSIDE && f.max.y == 880)
            .map(area)
            .sum();
        assert_eq!(rim, 100 * 100 - 92 * 92 + (28 * 28 - 20 * 20));
    }

    #[test]
    fn a_change_at_the_border_shows_in_the_next_chunk() {
        let edit = [(IVec3::new(32, 95, 3), BlockValue::EMPTY)];
        let chunk = ChunkPos { x: 0, z: 0 };
        let count = |edits| {
            let mesh = Mesher::default().mesh(&world(chunk, edits), chunk, None);
            sides(&mesh).len()
        };
        assert_eq!(count(&edit), count(&[]) + 1);
        assert!(cell_in_world(edit[0].0));
    }
}
