//! The boxes of overlays as triangles and lines (TER-09, C-09, G-03).

use brick_core::glam::{DVec3, Vec3};
use brick_core::render::OverlayBox;
use bytemuck::{Pod, Zeroable};

/// A corner of a translucent face.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct FaceVertex {
    /// Relative to the origin of the overlay.
    pub position: [f32; 3],
    /// sRGB color and opacity.
    pub rgba: [u8; 4],
}

/// A line with a width in pixels.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Line {
    /// The two ends, relative to the origin of the overlay.
    pub from: [f32; 3],
    /// See `from`.
    pub to: [f32; 3],
    /// sRGB color and opacity.
    pub rgba: [u8; 4],
}

/// The boxes of one overlay.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BoxData {
    /// World position of the origin.
    pub origin: DVec3,
    /// 3 vertices for each triangle.
    pub faces: Vec<FaceVertex>,
    pub lines: Vec<Line>,
}

/// Makes the triangles and lines of the boxes.
pub fn box_data(boxes: &[OverlayBox]) -> BoxData {
    let origin = boxes.first().map_or(DVec3::ZERO, |b| b.bounds.min.floor());
    let mut data = BoxData { origin, ..Default::default() };
    for item in boxes {
        let min = (item.bounds.min - origin).as_vec3();
        let max = (item.bounds.max - origin).as_vec3();
        let corner = |i: usize| {
            let pick = |axis: usize| if i >> axis & 1 == 1 { max[axis] } else { min[axis] };
            Vec3::new(pick(0), pick(1), pick(2)).to_array()
        };
        for axis in 0..3 {
            let (u, v) = (1 << ((axis + 1) % 3), 1 << ((axis + 2) % 3));
            if item.outline {
                for i in [0, u, v, u | v] {
                    let (from, to) = (corner(i), corner(i | 1 << axis));
                    data.lines.push(Line { from, to, rgba: item.rgba });
                }
                continue;
            }
            let far = 1 << axis;
            for quad in [[far, far | u, far | u | v, far | v], [0, v, u | v, u]] {
                for i in [0, 1, 2, 0, 2, 3] {
                    data.faces.push(FaceVertex { position: corner(quad[i]), rgba: item.rgba });
                }
            }
        }
    }
    data
}

#[cfg(test)]
mod tests {
    use super::*;
    use brick_core::math::Aabb;

    #[test]
    fn c_09_an_outline_has_12_lines_and_a_solid_box_has_6_faces_that_look_out() {
        let bounds = Aabb::new(DVec3::new(1e6, 80.0, 0.0), DVec3::new(1e6 + 40.0, 88.0, 20.0));
        let item = |outline| OverlayBox { bounds, rgba: [255, 0, 0, 128], outline };
        let lines = box_data(&[item(true)]);
        assert_eq!((lines.lines.len(), lines.faces.len()), (12, 0));
        let length: f32 =
            lines.lines.iter().map(|l| Vec3::from(l.from).distance(Vec3::from(l.to))).sum();
        assert_eq!(length, 4.0 * (40.0 + 8.0 + 20.0));

        let solid = box_data(&[item(false)]);
        assert_eq!((solid.lines.len(), solid.faces.len()), (0, 36));
        let center = Vec3::new(20.0, 4.0, 10.0);
        for t in solid.faces.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(t[i].position));
            assert!((b - a).cross(c - a).dot(a - center) > 0.0);
        }
        assert_eq!(box_data(&[]), BoxData::default());
    }
}
