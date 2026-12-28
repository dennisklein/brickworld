//! The shapes of repeated terrain details: studs and tubes (WLD-06, WLD-08).
//!
//! A stud has three levels of detail (VIS-07): a round one with a bevel, a simple one,
//! and none. Without a shape, the shader of the terrain draws a flat image of the stud.

use brick_core::units::{STUD_HEIGHT, STUD_RADIUS, TUBE_RADIUS};
use std::f32::consts::TAU;

/// The number of `f32` values of a vertex: position and normal.
pub const DETAIL_FLOATS: usize = 6;

/// A small mesh. The front of each triangle is on the outside.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DetailMesh {
    /// [`DETAIL_FLOATS`] values for each vertex.
    pub vertices: Vec<f32>,
    /// 3 values for each triangle.
    pub indices: Vec<u16>,
}

impl DetailMesh {
    /// A band around the Y axis between two circles, given as radius and height. The
    /// normals are the angles above the horizontal at the two circles. A negative
    /// `side` makes a band that looks to the axis.
    fn band(&mut self, sides: u16, low: [f32; 2], high: [f32; 2], slopes: [f32; 2], side: f32) {
        let first = (self.vertices.len() / DETAIL_FLOATS) as u16;
        for i in 0..sides {
            let (sin, cos) = (f32::from(i) / f32::from(sides) * TAU).sin_cos();
            for ([radius, height], slope) in [low, high].into_iter().zip(slopes) {
                let level = slope.cos() * side;
                self.vertices.extend([cos * radius, height, -sin * radius]);
                self.vertices.extend([cos * level, slope.sin(), -sin * level]);
            }
        }
        for i in 0..sides {
            let (a, b) = (first + 2 * i, first + 2 * ((i + 1) % sides));
            let quad = [a, b, b + 1, a, b + 1, a + 1];
            if side > 0.0 {
                self.indices.extend(quad);
            } else {
                self.indices.extend(quad.iter().rev());
            }
        }
    }

    /// A flat disc that looks up.
    fn disc(&mut self, sides: u16, radius: f32, height: f32) {
        let first = (self.vertices.len() / DETAIL_FLOATS) as u16;
        for i in 0..sides {
            let (sin, cos) = (f32::from(i) / f32::from(sides) * TAU).sin_cos();
            self.vertices.extend([cos * radius, height, -sin * radius, 0.0, 1.0, 0.0]);
        }
        for i in 1..sides - 1 {
            self.indices.extend([first, first + i, first + i + 1]);
        }
    }
}

/// A stud on the origin. `bevel` is the width of its round edge, or 0.
pub fn stud(sides: u16, bevel: f32) -> DetailMesh {
    let (radius, height) = (STUD_RADIUS as f32, STUD_HEIGHT as f32);
    let mut mesh = DetailMesh::default();
    mesh.band(sides, [radius, 0.0], [radius, height - bevel], [0.0; 2], 1.0);
    if bevel > 0.0 {
        let (low, high) = ([radius, height - bevel], [radius - bevel, height]);
        mesh.band(sides, low, high, [0.0, TAU / 4.0], 1.0);
    }
    mesh.disc(sides, radius - bevel, height);
    mesh
}

/// An open tube. Its lower end is on the origin, and it goes up into the block.
pub fn tube(sides: u16) -> DetailMesh {
    let (outer, inner, height) = (TUBE_RADIUS as f32, STUD_RADIUS as f32, STUD_HEIGHT as f32);
    let mut mesh = DetailMesh::default();
    mesh.band(sides, [outer, 0.0], [outer, height], [0.0; 2], 1.0);
    mesh.band(sides, [inner, 0.0], [inner, height], [0.0; 2], -1.0);
    mesh.band(sides, [inner, 0.0], [outer, 0.0], [-TAU / 4.0; 2], 1.0);
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;
    use brick_core::glam::Vec3;

    fn examine(mesh: &DetailMesh) {
        let part = |i: u16, at: usize| {
            Vec3::from_slice(&mesh.vertices[usize::from(i) * DETAIL_FLOATS + at..][..3])
        };
        for t in mesh.indices.chunks(3) {
            let [a, b, c] = [part(t[0], 0), part(t[1], 0), part(t[2], 0)];
            let face = (b - a).cross(c - a);
            assert!(face.length() > 1e-3);
            for &i in t {
                let normal = part(i, 3);
                assert!((normal.length() - 1.0).abs() < 1e-5);
                assert!(face.dot(normal) > -1e-3, "a face looks in: {a} {b} {c} {normal}");
            }
        }
    }

    #[test]
    fn vis_07_a_distant_stud_has_a_simpler_shape_of_the_same_size() {
        let (near, far) = (stud(20, 0.6), stud(8, 0.0));
        assert!(far.indices.len() * 4 < near.indices.len());
        for mesh in [&near, &far] {
            examine(mesh);
            let vertices = mesh.vertices.chunks(DETAIL_FLOATS);
            let top = vertices.clone().map(|v| v[1]).fold(0.0, f32::max);
            let width = vertices.map(|v| v[0]).fold(0.0, f32::max);
            assert_eq!((width, top), (STUD_RADIUS as f32, STUD_HEIGHT as f32));
        }
    }

    #[test]
    fn wld_08_a_tube_is_open_and_its_faces_look_out() {
        let mesh = tube(16);
        examine(&mesh);
        assert!(mesh.vertices.chunks(DETAIL_FLOATS).all(|v| v[0].hypot(v[2]) > 5.9));
    }
}
