//! The images of the brick picker (CAT-05).

use crate::raster::{View, rasterize};
use brick_core::glam::{DVec3, Vec3};
use brick_core::pack::{BrickGeometry, Thumbnail};
use image_webp::{ColorType, WebPEncoder};

/// Width and height of one image in pixels.
const SIZE: usize = 160;
/// The number of images in one row of the sheet.
const COLUMNS: usize = 10;
/// Each pixel is the mean of this many samples in a row and in a column.
const SAMPLES: usize = 4;
/// The color of the body: a light gray, on which all prints are easy to see. It is neutral,
/// so the color steps of the image file do not give it a tint.
const BODY: Vec3 = Vec3::splat(0.74);

/// An sRGB image with transparency.
pub type Image = Vec<[u8; 4]>;

/// The place of image `index` in the sheet.
pub fn place(index: usize) -> Thumbnail {
    let (x, y) = (index % COLUMNS * SIZE, index / COLUMNS * SIZE);
    Thumbnail { x: x as u32, y: y as u32, size: SIZE as u32 }
}

/// Joins the images into one sheet and gives it as a WebP file.
pub fn sheet(images: &[Image]) -> Result<Vec<u8>, String> {
    let (width, height) = (COLUMNS * SIZE, images.len().div_ceil(COLUMNS) * SIZE);
    let mut sheet = vec![0; width * height * 4];
    for (i, image) in images.iter().enumerate() {
        let at = place(i);
        for (y, row) in image.as_chunks::<SIZE>().0.iter().enumerate() {
            let start = ((at.y as usize + y) * width + at.x as usize) * 4;
            sheet[start..start + SIZE * 4].copy_from_slice(row.as_flattened());
        }
    }
    let mut file = Vec::new();
    WebPEncoder::new(&mut file)
        .encode(&sheet, width as u32, height as u32, ColorType::Rgba8)
        .map_err(|error| format!("could not make the image file: {error}"))?;
    Ok(file)
}

/// Draws one brick as in the brick picker, from the front and from above. `edges` are its
/// edge lines in brick space.
pub fn draw(mesh: &BrickGeometry, edges: &[[DVec3; 2]]) -> Image {
    draw_from(mesh, edges, 32.0)
}

/// Draws one brick. A negative elevation looks at it from below.
pub fn draw_from(mesh: &BrickGeometry, edges: &[[DVec3; 2]], elevation: f64) -> Image {
    let point = |i: u32| Vec3::from_slice(&mesh.positions[i as usize * 3..][..3]).as_dvec3();
    let corners: Vec<[u32; 3]> = mesh.indices.as_chunks().0.to_vec();
    let triangles: Vec<[DVec3; 3]> = corners.iter().map(|t| t.map(point)).collect();
    // The front of an LDraw part is its -Z side, which is +Z in brick space.
    let size = SIZE * SAMPLES;
    let view = View::around(&triangles, 30_f64.to_radians(), elevation.to_radians(), size);
    let pixels = rasterize(&triangles, &view);

    let mut samples: Vec<Option<Vec3>> = pixels
        .iter()
        .map(|pixel| {
            let pixel = pixel.as_ref()?;
            let vertices = corners[pixel.triangle];
            let normal: Vec3 = vertices
                .iter()
                .zip(pixel.weights)
                .map(|(&i, w)| Vec3::from_slice(&mesh.normals[i as usize * 3..][..3]) * w as f32)
                .sum();
            let tint = &mesh.tints[vertices[0] as usize * 4..][..4];
            let color = match tint[3] {
                0 => BODY,
                _ => Vec3::new(tint[0].into(), tint[1].into(), tint[2].into()) / 255.0,
            };
            Some(shade(color, normal.normalize_or_zero(), view.toward.as_vec3()))
        })
        .collect();
    for edge in edges {
        let [a, b] = edge.map(|p| view.project(p));
        let steps = (b - a).truncate().length().ceil().max(1.0);
        for i in 0..=steps as usize {
            let p = a.lerp(b, i as f64 / steps);
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let (x, y) = (p.x as usize + dx, p.y as usize + dy);
                if x >= size || y >= size {
                    continue;
                }
                // An edge line shows if no face is in front of it.
                let index = y * size + x;
                if pixels[index].is_none_or(|pixel| pixel.depth < p.z + 0.6) {
                    let below = samples[index].unwrap_or(BODY * 0.6);
                    samples[index] = Some(below.min(BODY) * 0.45);
                }
            }
        }
    }

    let mut image = vec![[0; 4]; SIZE * SIZE];
    for (i, pixel) in image.iter_mut().enumerate() {
        let (left, top) = (i % SIZE * SAMPLES, i / SIZE * SAMPLES);
        let block = (0..SAMPLES * SAMPLES)
            .filter_map(|k| samples[(top + k / SAMPLES) * size + left + k % SAMPLES]);
        let (sum, count) = block.fold((Vec3::ZERO, 0), |(sum, n), color| (sum + color, n + 1));
        if count > 0 {
            // Steps of 4 make the file much smaller, and you do not see them.
            let color = (sum / count as f32 * 63.75).round() * 4.0;
            let color = color.clamp(Vec3::ZERO, Vec3::splat(255.0));
            let alpha = count * 255 / (SAMPLES * SAMPLES);
            *pixel = [color.x as u8, color.y as u8, color.z as u8, alpha as u8];
        }
    }
    image
}

/// Plastic with one light from the upper left and a small shine.
fn shade(color: Vec3, normal: Vec3, toward: Vec3) -> Vec3 {
    let light = Vec3::new(-0.3, 0.8, 0.75).normalize();
    let diffuse = normal.dot(light).max(0.0);
    let shine = normal.dot((light + toward).normalize()).max(0.0).powi(40);
    color * (0.5 + 0.12 * normal.y.max(0.0) + 0.45 * diffuse) + Vec3::splat(0.12 * shine)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cat_05_the_images_are_next_to_each_other_in_the_sheet() {
        assert_eq!(place(0), Thumbnail { x: 0, y: 0, size: 160 });
        assert_eq!(place(12), Thumbnail { x: 320, y: 160, size: 160 });
        let image = vec![[9, 8, 7, 255]; SIZE * SIZE];
        let file = sheet(&vec![image; 11]).unwrap();
        assert_eq!((&file[..4], &file[8..12]), (&b"RIFF"[..], &b"WEBP"[..]));
    }
}
