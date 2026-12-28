//! Makes the vertex data of the stub renderer. This part has no WebGL, so it has tests.

use brick_core::camera::CameraPose;
use brick_core::colors::{COLORS, ColorId};
use brick_core::glam::{DVec3, Mat4};
use brick_core::pack::BrickPack;
use brick_core::render::TerrainChunkMesh;
use brick_core::state::Place;
use brick_core::units::FIELD_OF_VIEW_DEGREES;
use brick_core::world::{Frame, World};

/// The number of `f32` values of one vertex: position, normal, color.
pub const VERTEX_FLOATS: usize = 9;

/// Vertices and triangles, ready for a WebGL buffer.
#[derive(Default, Debug, PartialEq)]
pub struct MeshData {
    /// [`VERTEX_FLOATS`] values for each vertex. Positions are relative to `origin`.
    pub vertices: Vec<f32>,
    /// 3 values for each triangle.
    pub indices: Vec<u32>,
    /// World position of the mesh origin.
    pub origin: DVec3,
}

fn rgb(color: ColorId) -> [f32; 3] {
    COLORS[color.index() as usize].rgb.map(|c| f32::from(c) / 255.0)
}

/// All bricks that the player sees in this place, as one mesh.
pub fn brick_mesh(world: &World, pack: &BrickPack, place: Place) -> MeshData {
    let mut data = MeshData::default();
    let in_studio = place == Place::Studio;
    for brick in world.bricks().filter(|brick| (brick.frame == Frame::Studio) == in_studio) {
        let Some(def) = pack.get(brick.part) else { continue };
        let shape = &def.lods[0];
        let first = (data.vertices.len() / VERTEX_FLOATS) as u32;
        let to_world = |local: DVec3| {
            let in_frame = brick.pos.as_dvec3() + brick.rot.apply_f64(local);
            world.frame_to_world(brick.frame, in_frame)
        };
        let zero = to_world(DVec3::ZERO);
        let body = rgb(brick.color);
        for i in 0..shape.vertex_count() {
            let at = |values: &[f32]| {
                DVec3::new(values[i * 3].into(), values[i * 3 + 1].into(), values[i * 3 + 2].into())
            };
            let position = to_world(at(&shape.positions));
            let normal = to_world(at(&shape.normals)) - zero;
            let tint = &shape.tints[i * 4..][..4];
            // COL-07: alpha 0 is the body color, alpha 255 is a fixed color.
            let color = if tint[3] == 0 {
                body
            } else {
                [tint[0], tint[1], tint[2]].map(|c| f32::from(c) / 255.0)
            };
            data.vertices.extend(position.as_vec3().to_array());
            data.vertices.extend(normal.as_vec3().to_array());
            data.vertices.extend(color);
        }
        data.indices.extend(shape.indices.iter().map(|index| first + index));
    }
    data
}

/// The mesh of one terrain chunk, without studs and tubes.
pub fn terrain_mesh(mesh: &TerrainChunkMesh) -> MeshData {
    let mut data =
        MeshData { origin: mesh.origin, indices: mesh.indices.clone(), ..Default::default() };
    for i in 0..mesh.positions.len() / 3 {
        data.vertices.extend(&mesh.positions[i * 3..][..3]);
        data.vertices.extend(mesh.normals[i * 3..][..3].iter().map(|&n| f32::from(n)));
        data.vertices.extend(ColorId::new(mesh.colors[i]).map_or([1.0, 0.0, 1.0], rgb));
    }
    data
}

/// The matrix from a space around the camera to the screen. The camera is at the
/// origin of that space, so large world positions keep their precision.
#[rustfmt::skip]
pub fn view_projection(camera: &CameraPose, aspect: f32) -> Mat4 {
    let view =
        Mat4::from_rotation_x(-camera.pitch as f32) * Mat4::from_rotation_y(-camera.yaw as f32);
    // The OpenGL projection for a right-handed space: depth goes from -1 to 1.
    let (near, far) = (4.0_f32, 80_000.0_f32);
    let focal = 1.0 / (FIELD_OF_VIEW_DEGREES.to_radians() / 2.0).tan();
    let projection = Mat4::from_cols_array(&[
        focal / aspect, 0.0, 0.0, 0.0,
        0.0, focal, 0.0, 0.0,
        0.0, 0.0, (far + near) / (near - far), -1.0,
        0.0, 0.0, 2.0 * far * near / (near - far), 0.0,
    ]);
    projection * view
}

/// The sky color: C-05 blue by default or night, and the dark studio (OBJ-01).
pub fn sky_color(place: Place, night_sky: bool) -> [f32; 3] {
    match (place, night_sky) {
        (Place::Studio, _) => [0.02, 0.02, 0.05],
        (_, true) => [0.03, 0.04, 0.10],
        (_, false) => [0.45, 0.70, 0.95],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use brick_core::glam::{IVec3, Vec3, Vec4Swizzles};
    use brick_core::rot::Rot;
    use brick_core::world::BrickInit;
    use brick_fixtures::fixture_pack;

    #[test]
    fn makes_one_mesh_of_the_bricks_of_the_place() {
        let pack = fixture_pack();
        let part = pack.find("fixture:tile-1x2").unwrap();
        let mut world = World::new();
        let pos = IVec3::new(100, 800, -60);
        let init =
            BrickInit { part, color: ColorId::RED, pos, rot: Rot::IDENTITY, frame: Frame::World };
        world.add_brick(init).unwrap();
        world.add_brick(BrickInit { frame: Frame::Studio, ..init }).unwrap();
        world.add_brick(BrickInit { frame: Frame::Studio, ..init }).unwrap();

        let shape = &pack.brick(part).lods[0];
        let in_world = brick_mesh(&world, &pack, Place::World);
        assert_eq!(in_world.vertices.len(), shape.vertex_count() * VERTEX_FLOATS);
        assert_eq!(in_world.indices.len(), shape.indices.len());
        let in_studio = brick_mesh(&world, &pack, Place::Studio);
        assert_eq!(in_studio.indices.len(), 2 * shape.indices.len());
        assert_eq!(*in_studio.indices.iter().max().unwrap() as usize, 2 * shape.vertex_count() - 1);

        // COL-07: the band of the tile keeps its color, the body has the brick color.
        let colors: Vec<&[f32]> =
            in_world.vertices.chunks(VERTEX_FLOATS).map(|v| &v[6..]).collect();
        assert!(colors.contains(&&[1.0, 1.0, 1.0][..]));
        assert!(colors.contains(&&rgb(ColorId::RED)[..]));
        let first = Vec3::from_slice(&in_world.vertices[..3]);
        assert!(first.distance(pos.as_vec3()) < 30.0);
    }

    #[test]
    fn the_camera_looks_at_the_point_in_front_of_it() {
        let camera = CameraPose { pos: DVec3::new(5e6, 0.0, 0.0), yaw: 0.7, pitch: -0.4 };
        let ahead = camera.direction().as_vec3() * 500.0;
        let clip = view_projection(&camera, 1.5) * ahead.extend(1.0);
        let screen = clip.xyz() / clip.w;
        assert!(screen.x.abs() < 1e-4 && screen.y.abs() < 1e-4 && (-1.0..1.0).contains(&screen.z));
    }

    #[test]
    fn c_05_the_sky_is_blue_until_the_player_sets_the_night_sky() {
        let blue = sky_color(Place::World, false);
        assert!(blue[2] > 0.9);
        assert!(sky_color(Place::World, true)[2] < 0.2);
        assert_eq!(sky_color(Place::Studio, false), sky_color(Place::Studio, true));
    }
}
