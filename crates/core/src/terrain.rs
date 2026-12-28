//! The terrain contract. The `brick-terrain` crate implements it.
//!
//! Terrain is a grid of terrain blocks (WLD-01). A block is not a brick. The game
//! generates the terrain from a seed (WLD-02, G-06) and keeps only the cells that the
//! player changed. See [`crate::units`] for the cell grid.

use crate::colors::ColorId;
use crate::math::{Aabb, Ray};
use crate::pack::{BrickPack, Connector};
use crate::render::TerrainChunkMesh;
use crate::rot::Axis;
use crate::units::{CHUNK_STUDS, PLATE, STUD, WORLD_HEIGHT_PLATES};
use crate::world::World;
use glam::{DVec3, IVec3};

/// The content of one cell in 1 byte. 0 is empty. If not 0: bits 0 to 3 contain the
/// color index + 1, and bit 4 says that the block is a smooth tile (WLD-07).
/// Save files store this byte, so its bits never change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct BlockValue(pub u8);

impl BlockValue {
    /// No block.
    pub const EMPTY: BlockValue = BlockValue(0);
    const TILE_BIT: u8 = 0x10;

    /// A block with this color. `tile`: a smooth top without a stud.
    pub const fn new(color: ColorId, tile: bool) -> Self {
        BlockValue((color.index() + 1) | if tile { Self::TILE_BIT } else { 0 })
    }

    /// True for a cell without a block.
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The color of the block. `None` for an empty cell.
    pub fn color(self) -> Option<ColorId> {
        ColorId::new((self.0 & 0x0F).wrapping_sub(1))
    }

    /// True for a smooth tile.
    pub const fn is_tile(self) -> bool {
        self.0 & Self::TILE_BIT != 0
    }
}

/// Integer cell coordinates (cx, cy, cz).
pub type Cell = IVec3;

/// Size of a cell in LDU.
pub const CELL_SIZE: IVec3 = IVec3::new(STUD, PLATE, STUD);

/// The cell that contains a point.
pub fn cell_of_point(p: DVec3) -> Cell {
    (p / CELL_SIZE.as_dvec3()).floor().as_ivec3()
}

/// The box that a cell fills.
pub fn cell_box(cell: Cell) -> Aabb {
    Aabb::from_ints(cell * CELL_SIZE, (cell + IVec3::ONE) * CELL_SIZE)
}

/// The base of the stud of a block: the center of its top face.
pub fn cell_stud(cell: Cell) -> IVec3 {
    cell * CELL_SIZE + IVec3::new(STUD / 2, PLATE, STUD / 2)
}

/// True when the cell is in the height range of the world.
pub fn cell_in_world(cell: Cell) -> bool {
    (0..WORLD_HEIGHT_PLATES).contains(&cell.y)
}

/// Coordinates of a chunk. A chunk has the full world height.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ChunkPos {
    /// Chunk number along X.
    pub x: i32,
    /// Chunk number along Z.
    pub z: i32,
}

impl ChunkPos {
    /// The chunk of a cell.
    pub fn of_cell(cell: Cell) -> Self {
        Self { x: cell.x.div_euclid(CHUNK_STUDS), z: cell.z.div_euclid(CHUNK_STUDS) }
    }

    /// The cell with this index in the chunk. See [`cell_index_in_chunk`].
    pub fn cell(self, index: u32) -> Cell {
        let n = CHUNK_STUDS as u32;
        IVec3::new(
            self.x * CHUNK_STUDS + (index % n) as i32,
            (index / (n * n)) as i32,
            self.z * CHUNK_STUDS + (index / n % n) as i32,
        )
    }
}

/// Index of a cell in its chunk: x + 32 * (z + 32 * y), with x and z inside the chunk.
/// The cell must be in the world.
pub fn cell_index_in_chunk(cell: Cell) -> u32 {
    let n = CHUNK_STUDS;
    (cell.x.rem_euclid(n) + n * (cell.z.rem_euclid(n) + n * cell.y)) as u32
}

/// A new content for one cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockEdit {
    /// The cell.
    pub cell: Cell,
    /// Its new content.
    pub value: BlockValue,
}

/// What a ray hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TerrainHit {
    /// The block.
    pub cell: Cell,
    /// The side of the block that the ray hit: the axis that points out of it.
    pub face: Axis,
    /// The hit point.
    pub point: DVec3,
    /// Distance from the ray origin in LDU.
    pub distance: f64,
}

/// What the player did. The sound module selects its sound from this (G-25).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerrainChangeReason {
    /// New blocks.
    Place,
    /// Deleted blocks.
    Dig,
    /// Blocks with a new color.
    Paint,
}

/// One call of [`Terrain::set_blocks`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TerrainChange {
    /// What the player did.
    pub reason: TerrainChangeReason,
    /// The number of changed cells.
    pub count: usize,
    /// A box that contains all changed cells, in LDU.
    pub bounds: Aabb,
}

/// The changed cells of one chunk.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChunkEdits {
    /// The chunk.
    pub chunk: Option<ChunkPos>,
    /// [`cell_index_in_chunk`] of each changed cell, in rising order.
    pub indices: Vec<u32>,
    /// The [`BlockValue`] byte of each changed cell.
    pub values: Vec<u8>,
}

/// The part of the save file that the terrain owns: only the changed cells.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TerrainEdits {
    /// One entry for each chunk with changes. `chunk` is always `Some`.
    pub chunks: Vec<ChunkEdits>,
}

/// A new, changed or removed mesh of a chunk.
#[derive(Clone, Debug, PartialEq)]
pub struct ChunkMeshUpdate {
    /// The chunk.
    pub chunk: ChunkPos,
    /// The mesh. `None`: the chunk went out of memory.
    pub mesh: Option<TerrainChunkMesh>,
}

/// The terrain of the world.
pub trait Terrain {
    /// G-06: the seed of this world.
    fn seed(&self) -> u32;
    /// UI-02: the number of chunks in memory.
    fn chunk_count(&self) -> usize;
    /// G-28: where a new world starts and where the key H goes. A camera position.
    fn start_point(&self) -> DVec3;

    /// The content of a cell, with the changes of the player. Also for chunks that
    /// are not in memory.
    fn block(&self, cell: Cell) -> BlockValue;
    /// Changes cells in the world. It does not examine bricks: the Terrain tool does
    /// that (G-02). Cells outside the world are ignored.
    fn set_blocks(&mut self, edits: &[BlockEdit], reason: TerrainChangeReason);

    /// C-09: the meshes show the blocks of this box as if they were deleted, with the
    /// walls and the floor of the hole. `None` shows all blocks again. It changes only
    /// the meshes: all other methods continue to see the blocks. The box goes from the
    /// first cell to the second cell, and it contains both.
    fn hide_box(&mut self, hidden: Option<(Cell, Cell)>);

    /// The first block that the ray hits within `max_distance` LDU.
    fn raycast(&self, ray: &Ray, max_distance: f64) -> Option<TerrainHit>;
    /// True when a block overlaps the box. Bricks cannot go into terrain.
    fn box_hits_terrain(&self, bounds: &Aabb) -> bool;
    /// Adds the connectors of terrain in a box to `out`, in world space: a stud on
    /// each block with an empty cell above it that is not a tile (WLD-06, SNP-02), and
    /// a socket below each block with an empty cell below it (WLD-08). Bricks that
    /// cover them are not examined.
    fn connectors(&self, bounds: &Aabb, out: &mut Vec<Connector>);

    /// Loads and unloads chunks around `center` and makes their meshes. The game loop
    /// calls it each frame in the world, so it must return quickly: it does only a
    /// small part of the work in each call. It adds and unloads scenery bricks in
    /// `world` (WLD-04).
    fn update(
        &mut self,
        center: DVec3,
        render_distance_chunks: u32,
        world: &mut World,
        pack: &BrickPack,
    );
    /// The mesh changes since the last call. The game loop gives them to the renderer.
    fn take_chunk_meshes(&mut self) -> Vec<ChunkMeshUpdate>;

    /// The calls of `set_blocks` in this frame. Only tools change terrain, and they
    /// run first in a frame, so each feature and service sees the changes in the
    /// frame in which they came.
    fn changes(&self) -> &[TerrainChange];
    /// A number that increases with each change that the save file must keep.
    fn revision(&self) -> u64;
    /// Empties `changes`. The game loop calls it at the end of each frame.
    fn end_frame(&mut self);

    /// The data for the save file.
    fn export_edits(&self) -> TerrainEdits;
    /// Starts a different world. An empty `edits` gives a new world.
    fn reset(&mut self, seed: u32, edits: &TerrainEdits);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wld_07_a_block_keeps_color_and_tile_in_one_byte() {
        for color in ColorId::all() {
            for tile in [false, true] {
                let value = BlockValue::new(color, tile);
                assert!(!value.is_empty());
                assert_eq!(value.color(), Some(color));
                assert_eq!(value.is_tile(), tile);
            }
        }
        assert_eq!(BlockValue::EMPTY.color(), None);
        // Save files contain these bytes.
        assert_eq!(BlockValue::new(ColorId::RED, false).0, 1);
        assert_eq!(BlockValue::new(ColorId::TRANS_NEON_ORANGE, true).0, 0x1B);
    }

    #[test]
    fn cells_and_chunks_work_for_negative_coordinates() {
        assert_eq!(cell_of_point(DVec3::new(-0.5, 8.0, 39.9)), IVec3::new(-1, 1, 1));
        assert_eq!(cell_stud(IVec3::new(-1, 1, 1)), IVec3::new(-10, 16, 30));
        let cell = IVec3::new(-1, 5, 70);
        let chunk = ChunkPos::of_cell(cell);
        assert_eq!(chunk, ChunkPos { x: -1, z: 2 });
        assert_eq!(chunk.cell(cell_index_in_chunk(cell)), cell);
        assert!(cell_in_world(cell) && !cell_in_world(IVec3::new(0, 384, 0)));
    }
}
