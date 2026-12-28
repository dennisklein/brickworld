//! Camera, shadow and clip-volume mathematics.
//!
//! All matrices work on positions relative to the camera, because the graphics card has
//! only 32-bit numbers (see `brick_core::render`).

use brick_core::camera::CameraPose;
use brick_core::glam::{DVec3, Mat4, Vec3, Vec4, Vec4Swizzles};
use brick_core::units::{CHUNK_STUDS, FIELD_OF_VIEW_DEGREES, PLATE, STUD, WORLD_HEIGHT_PLATES};

/// The distance of the near clip plane in LDU.
pub const NEAR: f32 = 4.0;
/// The distance of the far clip plane in LDU: more than the largest render distance.
pub const FAR: f32 = 24_000.0;
/// The number of shadow maps. Each one is larger and less exact than the one before.
pub const CASCADES: usize = 3;
/// A chunk in LDU.
pub const CHUNK_SIZE: f32 = (CHUNK_STUDS * STUD) as f32;

/// The camera of one frame, at the origin of its space.
#[derive(Clone, Copy, Debug)]
pub struct View {
    /// From camera-relative positions to clip space.
    pub view_projection: Mat4,
    /// The unit vector to the right.
    pub right: Vec3,
    /// The unit vector up.
    pub up: Vec3,
    /// The unit vector along which the camera looks.
    pub forward: Vec3,
    /// Half of the image size at a distance of 1, horizontal and vertical.
    pub tangent: (f32, f32),
}

impl View {
    /// The view of a pose with an image of this `aspect` (width / height).
    #[rustfmt::skip]
    pub fn new(camera: &CameraPose, aspect: f32) -> Self {
        let turn = Mat4::from_rotation_y(camera.yaw as f32)
            * Mat4::from_rotation_x(camera.pitch as f32);
        let tangent = (FIELD_OF_VIEW_DEGREES.to_radians() / 2.0).tan();
        // The OpenGL projection for a right-handed space: depth goes from -1 to 1.
        let projection = Mat4::from_cols_array(&[
            1.0 / (tangent * aspect), 0.0, 0.0, 0.0,
            0.0, 1.0 / tangent, 0.0, 0.0,
            0.0, 0.0, (FAR + NEAR) / (NEAR - FAR), -1.0,
            0.0, 0.0, 2.0 * FAR * NEAR / (NEAR - FAR), 0.0,
        ]);
        Self {
            view_projection: projection * turn.transpose(),
            right: turn.x_axis.xyz(),
            up: turn.y_axis.xyz(),
            forward: -turn.z_axis.xyz(),
            tangent: (tangent * aspect, tangent),
        }
    }
}

/// The volume that a matrix shows. It finds what is fully outside.
#[derive(Clone, Copy, Debug)]
pub struct ClipVolume {
    planes: [Vec4; 6],
}

impl ClipVolume {
    /// The volume of a matrix to OpenGL clip space.
    pub fn new(matrix: &Mat4) -> Self {
        let row = |i: usize| matrix.row(i);
        let planes = [
            row(3) + row(0),
            row(3) - row(0),
            row(3) + row(1),
            row(3) - row(1),
            row(3) + row(2),
            row(3) - row(2),
        ];
        Self { planes: planes.map(|plane| plane / plane.xyz().length()) }
    }

    /// False when the sphere is outside.
    pub fn shows_sphere(&self, center: Vec3, radius: f32) -> bool {
        self.planes.iter().all(|plane| plane.xyz().dot(center) + plane.w > -radius)
    }

    /// False when the box is outside. It can be true for a box that is near a corner.
    pub fn shows_box(&self, min: Vec3, max: Vec3) -> bool {
        self.planes.iter().all(|plane| {
            let nearest = Vec3::select(plane.xyz().cmpgt(Vec3::ZERO), max, min);
            plane.xyz().dot(nearest) + plane.w > 0.0
        })
    }
}

/// One shadow map: a square of the world that the sun sees.
#[derive(Clone, Copy, Debug)]
pub struct Cascade {
    /// The world position at the center of the map.
    pub anchor: DVec3,
    /// From positions relative to `anchor` to the clip space of the map.
    pub matrix: Mat4,
    /// The size of one map pixel in LDU.
    pub texel: f32,
}

impl Cascade {
    /// The matrix for positions relative to a camera.
    pub fn matrix_for(&self, camera: DVec3) -> Mat4 {
        self.matrix * Mat4::from_translation((camera - self.anchor).as_vec3())
    }
}

/// Half of the width of each shadow map in LDU. The last one covers the visible world.
pub fn cascade_radii(render_distance: f32) -> [f32; CASCADES] {
    [820.0, 2_900.0, (render_distance * CHUNK_SIZE).clamp(3_000.0, 10_240.0)]
}

/// Puts a shadow map around `center`. The map moves only in steps of full pixels, so the
/// edges of shadows do not flicker when the camera moves.
#[rustfmt::skip]
pub fn fit_cascade(center: DVec3, radius: f32, to_sun: Vec3, map_size: u32) -> Cascade {
    let forward = to_sun.normalize();
    let right = Vec3::Y.cross(forward).normalize();
    let up = forward.cross(right);
    let texel = 2.0 * radius / map_size as f32;
    let step = f64::from(texel);
    let snapped = |axis: Vec3| {
        let axis = axis.as_dvec3();
        axis * (center.dot(axis) / step).floor() * step
    };
    let along = forward.as_dvec3();
    let anchor = snapped(right) + snapped(up) + along * center.dot(along);
    // The depth range contains each object of the world that can put a shadow on the
    // map: up to the full height of the world, along the direction of the sun.
    let depth = radius * 1.5 + (WORLD_HEIGHT_PLATES * PLATE) as f32 / forward.y;
    let (s, d) = (1.0 / radius, -1.0 / depth);
    let matrix = Mat4::from_cols_array(&[
        right.x * s, up.x * s, forward.x * d, 0.0,
        right.y * s, up.y * s, forward.y * d, 0.0,
        right.z * s, up.z * s, forward.z * d, 0.0,
        0.0, 0.0, 0.0, 1.0,
    ]);
    Cascade { anchor, matrix, texel }
}

/// The distance from the origin to the nearest point of a box.
pub fn distance_to_box(min: Vec3, max: Vec3) -> f32 {
    Vec3::ZERO.clamp(min, max).length()
}

/// G-16: the horizontal distances in LDU between which the world fades into the sky.
/// Only the last chunk fades.
pub fn fade_range(render_distance: u32) -> (f32, f32) {
    let end = render_distance as f32 * CHUNK_SIZE;
    (end - CHUNK_SIZE, end)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pose(yaw: f64, pitch: f64) -> CameraPose {
        CameraPose { pos: DVec3::new(5e6, 0.0, 0.0), yaw, pitch }
    }

    #[test]
    fn cam_04_the_view_agrees_with_the_direction_of_the_camera() {
        let camera = pose(0.7, -0.4);
        let view = View::new(&camera, 1.5);
        assert!(view.forward.distance(camera.direction().as_vec3()) < 1e-5);
        assert!(view.right.cross(view.up).distance(-view.forward) < 1e-5);
        let clip = view.view_projection * (view.forward * 500.0).extend(1.0);
        let screen = clip.xyz() / clip.w;
        assert!(screen.x.abs() < 1e-4 && screen.y.abs() < 1e-4 && screen.z.abs() < 1.0);
        // The top right corner of the image.
        let corner = view.forward + view.right * view.tangent.0 + view.up * view.tangent.1;
        let clip = view.view_projection * (corner * 500.0).extend(1.0);
        assert!((clip.xy() / clip.w).distance(brick_core::glam::Vec2::ONE) < 1e-3);
    }

    #[test]
    fn the_clip_volume_removes_only_what_is_outside() {
        let volume = ClipVolume::new(&View::new(&pose(0.0, 0.0), 1.5).view_projection);
        assert!(volume.shows_sphere(Vec3::new(0.0, 0.0, -100.0), 1.0));
        assert!(!volume.shows_sphere(Vec3::new(0.0, 0.0, 100.0), 1.0));
        assert!(volume.shows_sphere(Vec3::new(0.0, 0.0, 10.0), 20.0));
        let block = |x: f32, z: f32| {
            let min = Vec3::new(x, -10.0, z);
            volume.shows_box(min, min + 20.0)
        };
        assert!(block(-10.0, -500.0) && !block(-10.0, 100.0) && !block(4000.0, -500.0));
    }

    #[test]
    fn vis_02_a_shadow_map_moves_in_steps_of_its_pixels() {
        let sun = Vec3::new(0.4, 0.8, 0.3);
        let at = |x: f64| fit_cascade(DVec3::new(x, 700.0, 0.0), 1024.0, sun, 2048);
        assert_eq!(at(0.0).texel, 1.0);
        let point = DVec3::new(40.0, 700.0, -30.0);
        let pixel = |cascade: Cascade| {
            let clip = cascade.matrix * (point - cascade.anchor).as_vec3().extend(1.0);
            assert!(clip.xyz().abs().max_element() < 1.0);
            clip.xy() * 1024.0
        };
        let moved = pixel(at(0.0)) - pixel(at(13.37));
        assert!(moved.distance(moved.round()) < 1e-2, "{moved}");
        // The camera-relative matrix gives the same result.
        let (camera, cascade) = (DVec3::new(20.0, 600.0, 5.0), at(0.0));
        let clip = cascade.matrix_for(camera) * (point - camera).as_vec3().extend(1.0);
        assert!((clip.xy() * 1024.0).distance(pixel(cascade)) < 1e-2);
        // What is nearer to the sun has a smaller depth.
        let depth = |p: Vec3| (cascade.matrix * p.extend(1.0)).z;
        assert!(depth(sun * 100.0) < depth(Vec3::ZERO));
    }

    #[test]
    fn g_16_only_the_last_chunk_fades() {
        assert_eq!(fade_range(8), (7.0 * 640.0, 8.0 * 640.0));
        assert_eq!(distance_to_box(Vec3::splat(-1.0), Vec3::splat(1.0)), 0.0);
        assert_eq!(distance_to_box(Vec3::new(3.0, -1.0, -1.0), Vec3::splat(5.0)), 3.0);
    }
}
