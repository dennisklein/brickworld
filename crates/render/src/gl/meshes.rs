//! Shapes in the memory of the graphics card: bricks, chunks, studs and overlays.

use super::device::{Attribute, Read, attribute, buffer, connect, vertex_array};
use crate::RenderError;
use crate::chunk::{ChunkData, DetailInstance, Split, TerrainVertex};
use crate::overlay::{BoxData, FaceVertex, Line};
use crate::shapes::{DETAIL_FLOATS, DetailMesh, stud, tube};
use brick_core::glam::{DVec3, IVec3, Vec3};
use brick_core::pack::BrickGeometry;
use brick_core::terrain::cell_of_point;
use glow::HasContext;

const TERRAIN: [Attribute; 4] = [
    attribute(0, 3, glow::FLOAT, Read::Float, 0),
    attribute(1, 3, glow::BYTE, Read::Float, 12),
    attribute(2, 1, glow::UNSIGNED_BYTE, Read::Integer, 15),
    attribute(3, 1, glow::UNSIGNED_BYTE, Read::Integer, 16),
];
const DETAIL: [Attribute; 2] =
    [attribute(0, 3, glow::FLOAT, Read::Float, 0), attribute(1, 3, glow::FLOAT, Read::Float, 12)];
const DETAIL_INSTANCE: [Attribute; 2] = [
    attribute(2, 3, glow::FLOAT, Read::Float, 0),
    attribute(3, 1, glow::UNSIGNED_INT, Read::Integer, 12),
];
const FACE: [Attribute; 2] = [
    attribute(0, 3, glow::FLOAT, Read::Float, 0),
    attribute(1, 4, glow::UNSIGNED_BYTE, Read::Normalized, 12),
];
const LINE: [Attribute; 3] = [
    attribute(0, 3, glow::FLOAT, Read::Float, 0),
    attribute(1, 3, glow::FLOAT, Read::Float, 12),
    attribute(2, 4, glow::UNSIGNED_BYTE, Read::Normalized, 24),
];

/// Objects that go away together.
#[derive(Default)]
struct Owned {
    arrays: Vec<glow::VertexArray>,
    buffers: Vec<glow::Buffer>,
}

impl Owned {
    fn delete(&self, gl: &glow::Context) {
        // SAFETY: the owner goes away with this call, so nothing uses the objects again.
        unsafe {
            self.arrays.iter().for_each(|array| gl.delete_vertex_array(*array));
            self.buffers.iter().for_each(|buffer| gl.delete_buffer(*buffer));
        }
    }
}

/// One shape of a brick. The renderer connects the instances before each draw.
pub struct PartMesh {
    pub array: glow::VertexArray,
    pub index_count: i32,
}

impl PartMesh {
    pub fn new(gl: &glow::Context, shape: &BrickGeometry) -> Result<Self, RenderError> {
        let array = vertex_array(gl)?;
        let list = |values: &[f32]| bytemuck::cast_slice(values).to_vec();
        for (location, count, kind, read, data) in [
            (0, 3, glow::FLOAT, Read::Float, list(&shape.positions)),
            (1, 3, glow::FLOAT, Read::Float, list(&shape.normals)),
            (2, 4, glow::UNSIGNED_BYTE, Read::Normalized, shape.tints.clone()),
        ] {
            buffer(gl, glow::ARRAY_BUFFER, &data)?;
            connect(gl, &[attribute(location, count, kind, read, 0)], 0, 0, false);
        }
        buffer(gl, glow::ELEMENT_ARRAY_BUFFER, bytemuck::cast_slice(&shape.indices))?;
        // SAFETY: a plain state call.
        unsafe { gl.bind_vertex_array(None) };
        Ok(Self { array, index_count: shape.indices.len() as i32 })
    }
}

/// A shape of a stud or a tube.
struct DetailShape {
    vertices: glow::Buffer,
    indices: glow::Buffer,
    index_count: i32,
}

impl DetailShape {
    fn new(gl: &glow::Context, mesh: &DetailMesh) -> Result<Self, RenderError> {
        // No vertex array may take the index buffer.
        // SAFETY: a plain state call.
        unsafe { gl.bind_vertex_array(None) };
        Ok(Self {
            vertices: buffer(gl, glow::ARRAY_BUFFER, bytemuck::cast_slice(&mesh.vertices))?,
            indices: buffer(gl, glow::ELEMENT_ARRAY_BUFFER, bytemuck::cast_slice(&mesh.indices))?,
            index_count: mesh.indices.len() as i32,
        })
    }
}

/// VIS-07: how a stud looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StudShape {
    /// Round, with a bevel.
    Fine = 0,
    /// A simple one.
    Simple = 1,
}

/// The shapes that all chunks share.
pub struct DetailShapes {
    studs: [DetailShape; 2],
    tube: DetailShape,
}

impl DetailShapes {
    pub fn new(gl: &glow::Context) -> Result<Self, RenderError> {
        Ok(Self {
            studs: [DetailShape::new(gl, &stud(18, 0.55))?, DetailShape::new(gl, &stud(9, 0.0))?],
            tube: DetailShape::new(gl, &tube(16))?,
        })
    }
}

/// The studs or the tubes of a chunk.
struct DetailList {
    /// One vertex array for each shape and for each half: opaque, then transparent.
    arrays: Vec<[glow::VertexArray; 2]>,
    counts: [i32; 2],
}

impl DetailList {
    fn new(
        gl: &glow::Context,
        shapes: &[&DetailShape],
        list: &Split<DetailInstance>,
        owned: &mut Owned,
    ) -> Result<Self, RenderError> {
        let counts = [list.opaque as i32, list.glass() as i32];
        if list.items.is_empty() {
            return Ok(Self { arrays: Vec::new(), counts });
        }
        let stride = size_of::<DetailInstance>();
        let data = buffer(gl, glow::ARRAY_BUFFER, bytemuck::cast_slice(&list.items))?;
        owned.buffers.push(data);
        let make = |shape: &DetailShape, start: usize| {
            let array = vertex_array(gl)?;
            // SAFETY: the buffers belong to this context.
            unsafe {
                gl.bind_buffer(glow::ARRAY_BUFFER, Some(shape.vertices));
                connect(gl, &DETAIL, DETAIL_FLOATS * size_of::<f32>(), 0, false);
                gl.bind_buffer(glow::ARRAY_BUFFER, Some(data));
                connect(gl, &DETAIL_INSTANCE, stride, start * stride, true);
                gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(shape.indices));
                gl.bind_vertex_array(None);
            }
            Ok::<_, RenderError>(array)
        };
        let mut arrays = Vec::new();
        for shape in shapes {
            let pair = [make(shape, 0)?, make(shape, list.opaque)?];
            owned.arrays.extend(pair);
            arrays.push(pair);
        }
        Ok(Self { arrays, counts })
    }

    fn draw(&self, gl: &glow::Context, shape: &DetailShape, number: usize, glass: bool) {
        let half = usize::from(glass);
        if self.counts[half] == 0 {
            return;
        }
        // SAFETY: the vertex array has the buffers of this shape.
        unsafe {
            gl.bind_vertex_array(Some(self.arrays[number][half]));
            gl.draw_elements_instanced(
                glow::TRIANGLES,
                shape.index_count,
                glow::UNSIGNED_SHORT,
                0,
                self.counts[half],
            );
        }
    }
}

/// A terrain chunk or a preview of blocks.
pub struct ChunkMesh {
    pub origin: DVec3,
    pub min: Vec3,
    pub max: Vec3,
    /// The cell of the origin, small enough for the shader.
    pub cell: IVec3,
    array: glow::VertexArray,
    counts: [i32; 2],
    studs: DetailList,
    tubes: DetailList,
    owned: Owned,
}

impl ChunkMesh {
    pub fn new(
        gl: &glow::Context,
        shapes: &DetailShapes,
        data: &ChunkData,
    ) -> Result<Self, RenderError> {
        let array = vertex_array(gl)?;
        let vertices = buffer(gl, glow::ARRAY_BUFFER, bytemuck::cast_slice(&data.vertices))?;
        connect(gl, &TERRAIN, size_of::<TerrainVertex>(), 0, false);
        let indices =
            buffer(gl, glow::ELEMENT_ARRAY_BUFFER, bytemuck::cast_slice(&data.indices.items))?;
        // SAFETY: a plain state call.
        unsafe { gl.bind_vertex_array(None) };
        let mut owned = Owned { arrays: vec![array], buffers: vec![vertices, indices] };
        let [fine, simple] = &shapes.studs;
        let studs = DetailList::new(gl, &[fine, simple], &data.studs, &mut owned)?;
        let tubes = DetailList::new(gl, &[&shapes.tube], &data.tubes, &mut owned)?;
        Ok(Self {
            origin: data.origin,
            min: data.min,
            max: data.max,
            cell: cell_of_point(data.origin + 0.5).rem_euclid(IVec3::splat(1 << 14)),
            array,
            counts: [data.indices.opaque as i32, data.indices.glass() as i32],
            studs,
            tubes,
            owned,
        })
    }

    /// True if the mesh has something for this pass.
    pub fn has(&self, glass: bool) -> bool {
        let half = usize::from(glass);
        self.counts[half] + self.studs.counts[half] + self.tubes.counts[half] > 0
    }

    pub fn draw_blocks(&self, gl: &glow::Context, glass: bool) {
        let half = usize::from(glass);
        let start = if glass { self.counts[0] * size_of::<u32>() as i32 } else { 0 };
        if self.counts[half] > 0 {
            // SAFETY: the vertex array has the buffers of this mesh.
            unsafe {
                gl.bind_vertex_array(Some(self.array));
                gl.draw_elements(glow::TRIANGLES, self.counts[half], glow::UNSIGNED_INT, start);
            }
        }
    }

    pub fn draw_studs(
        &self,
        gl: &glow::Context,
        shapes: &DetailShapes,
        shape: StudShape,
        glass: bool,
    ) {
        self.studs.draw(gl, &shapes.studs[shape as usize], shape as usize, glass);
    }

    pub fn draw_tubes(&self, gl: &glow::Context, shapes: &DetailShapes, glass: bool) {
        self.tubes.draw(gl, &shapes.tube, 0, glass);
    }

    pub fn delete(&self, gl: &glow::Context) {
        self.owned.delete(gl);
    }
}

/// The boxes of an overlay.
pub struct BoxMesh {
    pub origin: DVec3,
    pub faces: (glow::VertexArray, i32),
    pub lines: (glow::VertexArray, i32),
    owned: Owned,
}

impl BoxMesh {
    pub fn new(gl: &glow::Context, data: &BoxData) -> Result<Self, RenderError> {
        let faces = vertex_array(gl)?;
        let face_data = buffer(gl, glow::ARRAY_BUFFER, bytemuck::cast_slice(&data.faces))?;
        connect(gl, &FACE, size_of::<FaceVertex>(), 0, false);
        let lines = vertex_array(gl)?;
        let line_data = buffer(gl, glow::ARRAY_BUFFER, bytemuck::cast_slice(&data.lines))?;
        connect(gl, &LINE, size_of::<Line>(), 0, true);
        // SAFETY: a plain state call.
        unsafe { gl.bind_vertex_array(None) };
        Ok(Self {
            origin: data.origin,
            faces: (faces, data.faces.len() as i32),
            lines: (lines, data.lines.len() as i32),
            owned: Owned { arrays: vec![faces, lines], buffers: vec![face_data, line_data] },
        })
    }

    pub fn delete(&self, gl: &glow::Context) {
        self.owned.delete(gl);
    }
}
