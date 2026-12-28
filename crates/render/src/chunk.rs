//! Terrain meshes as bytes for the graphics card.
//!
//! COL-02: transparent blocks go into the second part of each list, because the glass
//! pass draws them after all opaque shapes.

use brick_core::colors::ColorId;
use brick_core::glam::{DVec3, IVec3, Vec3};
use brick_core::render::{TERRAIN_VERTEX_TILE, TerrainChunkMesh, TerrainInstances};
use brick_core::rot::Axis;
use brick_core::terrain::{BlockValue, CELL_SIZE, Cell, cell_stud};
use brick_core::units::STUD_HEIGHT;
use bytemuck::{Pod, Zeroable};

/// One vertex of a terrain mesh.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct TerrainVertex {
    /// Relative to the origin of the mesh.
    pub position: [f32; 3],
    /// A unit axis.
    pub normal: [i8; 3],
    /// The color index.
    pub color: u8,
    /// `TERRAIN_VERTEX_*` bits.
    pub flags: u8,
    /// The graphics card wants a multiple of 4 bytes.
    pub unused: [u8; 3],
}

/// One stud or tube.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct DetailInstance {
    /// Relative to the origin of the mesh.
    pub position: [f32; 3],
    /// The color index.
    pub color: u32,
}

/// A list whose first part is opaque and whose second part is transparent.
#[derive(Clone, Debug, PartialEq)]
pub struct Split<T> {
    /// All items.
    pub items: Vec<T>,
    /// The number of opaque items.
    pub opaque: usize,
}

impl<T> Split<T> {
    /// The number of transparent items.
    pub fn glass(&self) -> usize {
        self.items.len() - self.opaque
    }
}

/// A terrain mesh, ready for buffers.
#[derive(Clone, Debug, PartialEq)]
pub struct ChunkData {
    /// World position of the mesh origin.
    pub origin: DVec3,
    /// The box around the mesh and its studs, relative to `origin`.
    pub min: Vec3,
    /// See `min`.
    pub max: Vec3,
    pub vertices: Vec<TerrainVertex>,
    pub indices: Split<u32>,
    pub studs: Split<DetailInstance>,
    pub tubes: Split<DetailInstance>,
}

fn is_glass(color: u8) -> bool {
    ColorId::new(color).is_some_and(ColorId::is_transparent)
}

fn split_instances(list: &TerrainInstances) -> Split<DetailInstance> {
    let all = list.positions.as_chunks::<3>().0.iter().zip(&list.colors);
    let (mut items, mut glass) = (Vec::with_capacity(list.colors.len()), Vec::new());
    for (position, &color) in all {
        let instance = DetailInstance { position: *position, color: color.into() };
        if is_glass(color) { &mut glass } else { &mut items }.push(instance);
    }
    let opaque = items.len();
    items.append(&mut glass);
    Split { items, opaque }
}

/// Prepares a mesh. `None` for a mesh without content.
pub fn chunk_data(mesh: &TerrainChunkMesh) -> Option<ChunkData> {
    let positions = mesh.positions.as_chunks::<3>().0;
    let normals = mesh.normals.as_chunks::<3>().0;
    let vertices: Vec<TerrainVertex> = positions
        .iter()
        .zip(normals)
        .zip(mesh.colors.iter().zip(&mesh.flags))
        .map(|((&position, &normal), (&color, &flags))| TerrainVertex {
            position,
            normal,
            color,
            flags,
            unused: [0; 3],
        })
        .collect();
    let (mut items, mut glass) = (Vec::with_capacity(mesh.indices.len()), Vec::new());
    for triangle in mesh.indices.as_chunks::<3>().0 {
        let color = vertices.get(triangle[0] as usize)?.color;
        if is_glass(color) { &mut glass } else { &mut items }.extend_from_slice(triangle);
    }
    let opaque = items.len();
    items.append(&mut glass);
    let (studs, tubes) = (split_instances(&mesh.studs), split_instances(&mesh.tubes));

    let mut points = vertices.iter().map(|vertex| Vec3::from(vertex.position));
    let first = points.next()?;
    let (min, mut max) = points.fold((first, first), |(a, b), p| (a.min(p), b.max(p)));
    if !studs.items.is_empty() {
        max.y += STUD_HEIGHT as f32;
    }
    let indices = Split { items, opaque };
    Some(ChunkData { origin: mesh.origin, min, max, vertices, indices, studs, tubes })
}

/// The largest number of cells in the box around a preview. The reach of the tools
/// (G-13) and the height of the world give a smaller box.
const PREVIEW_CELL_LIMIT: i64 = 32_000_000;

/// TER-09: the mesh of the blocks of a preview, without the faces between two blocks.
/// Equal faces in one row become one face, because a preview can have 80,000 blocks.
pub fn preview_mesh(blocks: &[(Cell, BlockValue)]) -> Option<TerrainChunkMesh> {
    let first = blocks.first()?.0;
    let (low, high) = blocks
        .iter()
        .fold((first, first), |(low, high), (cell, _)| (low.min(*cell), high.max(*cell)));
    let size = high - low + IVec3::ONE;
    if size.as_i64vec3().element_product() > PREVIEW_CELL_LIMIT {
        return None;
    }
    let index = |cell: IVec3| (cell.x + size.x * (cell.z + size.z * cell.y)) as usize;
    let mut grid = vec![BlockValue::EMPTY; size.element_product() as usize];
    for &(cell, value) in blocks {
        grid[index(cell - low)] = value;
    }
    let at = |cell: IVec3| {
        let inside = cell.cmpge(IVec3::ZERO).all() && cell.cmplt(size).all();
        if inside { grid[index(cell)] } else { BlockValue::EMPTY }
    };

    let mut mesh = TerrainChunkMesh { origin: (low * CELL_SIZE).as_dvec3(), ..Default::default() };
    for &(cell, _) in blocks {
        let cell = cell - low;
        let value = at(cell);
        let Some(color) = value.color() else { continue };
        for face in Axis::ALL {
            let normal = face.vector();
            if !at(cell + normal).is_empty() {
                continue;
            }
            let axis = face as usize / 2;
            // A row of faces starts at a cell whose neighbor has no equal face.
            let row = if axis == 0 { IVec3::Z } else { IVec3::X };
            let equal = |cell: IVec3| at(cell) == value && at(cell + normal).is_empty();
            if !equal(cell - row) {
                let count = (1..).find(|&i| !equal(cell + row * i)).unwrap_or(1);
                let (min, max) =
                    (cell * CELL_SIZE, (cell + IVec3::ONE + row * (count - 1)) * CELL_SIZE);
                let flags =
                    if value.is_tile() && face == Axis::PY { TERRAIN_VERTEX_TILE } else { 0 };
                let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
                let start = (mesh.positions.len() / 3) as u32;
                for (a, b) in
                    [(min[u], min[v]), (max[u], min[v]), (max[u], max[v]), (min[u], max[v])]
                {
                    let mut corner = if normal[axis] > 0 { max } else { min };
                    (corner[u], corner[v]) = (a, b);
                    mesh.positions.extend(corner.as_vec3().to_array());
                    mesh.normals.extend(normal.to_array().map(|n| n as i8));
                    mesh.colors.push(color.index());
                    mesh.flags.push(flags);
                    mesh.shades.push(0);
                }
                let order = if normal[axis] > 0 { [0, 1, 2, 0, 2, 3] } else { [0, 2, 1, 0, 3, 2] };
                mesh.indices.extend(order.map(|i| start + i));
            }
            if face == Axis::PY && !value.is_tile() {
                mesh.studs.positions.extend(cell_stud(cell).as_vec3().to_array());
                mesh.studs.colors.push(color.index());
            }
        }
    }
    Some(mesh)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(x: i32, y: i32, color: ColorId, tile: bool) -> (Cell, BlockValue) {
        (IVec3::new(x, y, -7), BlockValue::new(color, tile))
    }

    #[test]
    fn ter_09_a_preview_has_studs_only_on_free_tops_and_no_inner_faces() {
        let blocks = [
            block(3, 5, ColorId::RED, false),
            block(3, 6, ColorId::RED, false),
            block(4, 5, ColorId::RED, true),
        ];
        let mesh = preview_mesh(&blocks).unwrap();
        assert_eq!(mesh.origin, DVec3::new(60.0, 40.0, -140.0));
        // 3 blocks have 18 faces. 2 pairs of faces touch.
        assert_eq!(mesh.indices.len(), (18 - 4) * 6);
        let row: Vec<_> = (0..200).map(|x| block(x, 0, ColorId::RED, false)).collect();
        let row = preview_mesh(&row).unwrap();
        assert_eq!((row.indices.len(), row.studs.colors.len()), (6 * 6, 200));
        assert_eq!(mesh.studs.positions, [10.0, 16.0, 10.0]);
        assert_eq!(mesh.flags.iter().filter(|&&f| f == TERRAIN_VERTEX_TILE).count(), 4);
        for t in mesh.indices.chunks(3) {
            let point = |i: u32| Vec3::from_slice(&mesh.positions[i as usize * 3..][..3]);
            let n = &mesh.normals[t[0] as usize * 3..][..3];
            let normal = Vec3::new(n[0].into(), n[1].into(), n[2].into());
            assert!((point(t[1]) - point(t[0])).cross(point(t[2]) - point(t[0])).dot(normal) > 0.0);
        }
        assert_eq!(preview_mesh(&[]), None);
    }

    #[test]
    fn col_02_transparent_blocks_come_after_the_opaque_blocks() {
        let glass = ColorId::TRANS_NEON_ORANGE;
        let blocks = [block(0, 0, glass, false), block(9, 0, ColorId::GRAY, false)];
        let data = chunk_data(&preview_mesh(&blocks).unwrap()).unwrap();
        assert_eq!((data.indices.opaque, data.indices.glass()), (36, 36));
        let color = |index: u32| data.vertices[index as usize].color;
        assert!(data.indices.items[..36].iter().all(|&i| color(i) == ColorId::GRAY.index()));
        assert!(data.indices.items[36..].iter().all(|&i| color(i) == glass.index()));
        assert_eq!((data.studs.opaque, data.studs.glass()), (1, 1));
        assert_eq!(data.studs.items[1].color, u32::from(glass.index()));
        assert_eq!((data.min, data.max), (Vec3::ZERO, Vec3::new(200.0, 12.0, 20.0)));
        assert_eq!(chunk_data(&TerrainChunkMesh::default()), None);
    }
}
