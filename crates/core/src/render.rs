//! The render contract. The `brick-render` crate implements it with WebGL 2.
//!
//! The renderer draws the bricks of the [`World`] store by itself: it reads the world
//! events and takes shapes from the brick pack. Other modules give it only what it
//! cannot know: terrain meshes, the ghost and overlays.
//!
//! It reads [`GameState`] to select what it shows: the world, or the studio build
//! alone in front of the star sky (OBJ-02). C-05: the world has the blue sky, and the
//! setting `night_sky` changes it to the night sky.
//!
//! LARGE COORDINATES. The world has no horizontal limit and its unit is the LDU, so
//! positions become large. The graphics card has only 32-bit numbers. Thus the
//! renderer subtracts the camera position with 64-bit numbers before it gives a
//! position to the graphics card, and vertex data stays near the origin of its mesh.

use crate::camera::CameraPose;
use crate::colors::ColorId;
use crate::math::Aabb;
use crate::pack::{BrickPack, PartIndex};
use crate::snap::SnapPose;
use crate::state::GameState;
use crate::terrain::{BlockValue, Cell, ChunkPos};
use crate::world::World;
use glam::DVec3;

/// Positions and colors of repeated terrain details. The renderer draws them with a
/// level of detail that depends on the distance (VIS-07).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TerrainInstances {
    /// 3 values for each instance: the base center, relative to the mesh origin.
    pub positions: Vec<f32>,
    /// The color index of each instance.
    pub colors: Vec<u8>,
}

/// Bit in [`TerrainChunkMesh::flags`]: the vertex is on the top of a smooth tile.
pub const TERRAIN_VERTEX_TILE: u8 = 1;
/// Bit in [`TerrainChunkMesh::flags`]: the vertex is on an underside.
pub const TERRAIN_VERTEX_UNDERSIDE: u8 = 2;

/// The mesh of one terrain chunk, without studs and tubes. The renderer gives it the
/// plastic look, the seams (UI-04), the brightness change (UI-05) and the fade at the
/// edge of the view (G-16).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TerrainChunkMesh {
    /// World position of the mesh origin.
    pub origin: DVec3,
    /// 3 values for each vertex, relative to `origin`.
    pub positions: Vec<f32>,
    /// 3 values for each vertex: a unit axis.
    pub normals: Vec<i8>,
    /// The color index of each vertex.
    pub colors: Vec<u8>,
    /// `TERRAIN_VERTEX_*` bits of each vertex. Seams do not show on tiles and undersides.
    pub flags: Vec<u8>,
    /// A random value of each vertex, the same for all vertices of one block (UI-05).
    pub shades: Vec<u8>,
    /// 3 values for each triangle.
    pub indices: Vec<u32>,
    /// WLD-06: studs on top of blocks.
    pub studs: TerrainInstances,
    /// WLD-08: tubes below blocks.
    pub tubes: TerrainInstances,
}

/// How the ghost looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GhostState {
    /// Green: a click places the brick.
    Valid,
    /// Red: a click does nothing.
    Invalid,
}

/// PRT-02: the preview of the held brick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GhostSpec {
    /// The held brick.
    pub part: PartIndex,
    /// Its color.
    pub color: ColorId,
    /// Where it shows.
    pub pose: SnapPose,
    /// Green or red.
    pub state: GhostState,
}

/// A box of an overlay, in world space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverlayBox {
    /// The box.
    pub bounds: Aabb,
    /// sRGB color and opacity.
    pub rgba: [u8; 4],
    /// True: only thin lines along the edges, for example the red box of a delete
    /// drag (C-09) or the outline of a cell (G-03). False: translucent faces.
    pub outline: bool,
}

/// Preview shapes of one owner, for example the Terrain tool during a drag (TER-09).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overlay {
    /// Boxes.
    pub boxes: Vec<OverlayBox>,
    /// Translucent terrain blocks, with small studs or flat for tiles.
    pub blocks: Vec<(Cell, BlockValue)>,
    /// Terrain cells that the renderer hides while this overlay is there (C-09).
    pub hidden_cells: Vec<Cell>,
}

/// What the renderer reads for one frame.
#[derive(Clone, Copy)]
pub struct RenderFrame<'a> {
    /// Bricks and objects.
    pub world: &'a World,
    /// Shapes.
    pub pack: &'a BrickPack,
    /// Place and settings.
    pub state: &'a GameState,
    /// The camera.
    pub camera: CameraPose,
    /// Seconds since the frame before.
    pub dt: f64,
}

/// Draws the game.
pub trait RenderHost {
    /// Adds or replaces the mesh of a chunk. `None` removes it.
    fn set_terrain_chunk(&mut self, chunk: ChunkPos, mesh: Option<TerrainChunkMesh>);
    /// Shows the ghost. `None` hides it.
    fn set_ghost(&mut self, ghost: Option<GhostSpec>);
    /// Shows or replaces the overlay of one owner. `None` removes it. `owner` is a
    /// fixed name such as "terrain-tool".
    fn set_overlay(&mut self, owner: &'static str, overlay: Option<Overlay>);
    /// Draws one frame.
    fn render(&mut self, frame: &RenderFrame);
    /// UI-02: frames per second, as an average.
    fn fps(&self) -> f32;
}
