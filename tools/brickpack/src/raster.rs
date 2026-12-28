//! A small rasterizer without a GPU. It makes the images of the brick picker, and it
//! tells which faces of a brick you can see.

use brick_core::glam::{DVec2, DVec3};

/// A camera that looks at a brick from far away, so there is no perspective.
pub struct View {
    center: DVec3,
    right: DVec3,
    up: DVec3,
    /// From the brick to the camera.
    pub toward: DVec3,
    /// Pixels for each LDU.
    scale: f64,
    /// Width and height in pixels.
    pub size: usize,
}

/// What one pixel shows.
#[derive(Clone, Copy)]
pub struct Pixel {
    pub triangle: usize,
    /// The weight of each corner of the triangle.
    pub weights: [f64; 3],
    /// Larger is nearer.
    pub depth: f64,
}

impl View {
    /// A view that shows all the triangles. An azimuth of 0 looks at the +Z side, and
    /// a positive elevation looks down.
    pub fn around(triangles: &[[DVec3; 3]], azimuth: f64, elevation: f64, size: usize) -> View {
        let toward = DVec3::new(
            azimuth.sin() * elevation.cos(),
            elevation.sin(),
            azimuth.cos() * elevation.cos(),
        );
        let right = DVec3::new(azimuth.cos(), 0.0, -azimuth.sin());
        let mut view =
            View { center: DVec3::ZERO, right, up: toward.cross(right), toward, scale: 1.0, size };
        let points =
            || triangles.iter().flatten().map(|p| DVec2::new(p.dot(right), p.dot(view.up)));
        let min = points().fold(DVec2::INFINITY, DVec2::min);
        let max = points().fold(DVec2::NEG_INFINITY, DVec2::max);
        let middle = (min + max) / 2.0;
        view.center = right * middle.x + view.up * middle.y;
        view.scale = size as f64 * 0.94 / (max - min).max_element().max(1.0);
        view
    }

    /// The pixel position and the depth of a point.
    pub fn project(&self, p: DVec3) -> DVec3 {
        let p = p - self.center;
        let half = self.size as f64 / 2.0;
        let x = half + p.dot(self.right) * self.scale;
        DVec3::new(x, half - p.dot(self.up) * self.scale, p.dot(self.toward))
    }
}

/// Draws the triangles. It leaves out the triangles that look away from the camera.
pub fn rasterize(triangles: &[[DVec3; 3]], view: &View) -> Vec<Option<Pixel>> {
    let mut pixels: Vec<Option<Pixel>> = vec![None; view.size * view.size];
    for (triangle, corners) in triangles.iter().enumerate() {
        let [a, b, c] = corners.map(|p| view.project(p));
        let side =
            |a: DVec3, b: DVec3, x: f64, y: f64| (b.x - a.x) * (y - a.y) - (b.y - a.y) * (x - a.x);
        // Y goes down in the image, so the front is clockwise there.
        let area = -side(a, b, c.x, c.y);
        if area <= 1e-9 {
            continue;
        }
        let limit = view.size as f64 - 1.0;
        let range = |values: [f64; 3]| {
            let low = values.iter().copied().fold(f64::INFINITY, f64::min);
            let high = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            (low - 0.5).ceil().max(0.0) as usize..=(high - 0.5).floor().clamp(-1.0, limit) as usize
        };
        if a.x.max(b.x).max(c.x) < 0.5 || a.y.max(b.y).max(c.y) < 0.5 {
            continue;
        }
        for y in range([a.y, b.y, c.y]) {
            for x in range([a.x, b.x, c.x]) {
                let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
                let weights =
                    [side(b, c, px, py), side(c, a, px, py), side(a, b, px, py)].map(|w| -w / area);
                if weights.iter().any(|w| *w < -1e-9) {
                    continue;
                }
                let depth = weights[0] * a.z + weights[1] * b.z + weights[2] * c.z;
                let pixel = &mut pixels[y * view.size + x];
                if pixel.is_none_or(|old| depth > old.depth) {
                    *pixel = Some(Pixel { triangle, weights, depth });
                }
            }
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_the_nearest_front_and_no_back() {
        let square = |z: f64| {
            let at = |x: f64, y: f64| DVec3::new(x, y, z);
            [
                [at(-9.0, -9.0), at(9.0, -9.0), at(9.0, 9.0)],
                [at(-9.0, -9.0), at(9.0, 9.0), at(-9.0, 9.0)],
            ]
        };
        let back = square(5.0).map(|[a, b, c]| [a, c, b]);
        let triangles = [square(0.0), square(3.0), back].concat();
        let view = View::around(&triangles, 0.0, 0.0, 20);
        let pixels = rasterize(&triangles, &view);
        assert!(pixels[0].is_none(), "there is a small border");
        assert!(matches!(pixels[20 * 10 + 5], Some(Pixel { triangle: 2 | 3, .. })));
        assert_eq!(pixels.iter().flatten().filter(|p| p.triangle < 2).count(), 0);
    }
}
