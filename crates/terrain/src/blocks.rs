//! The blocks of the world: the generated ground, and the cells that the player changed.

use crate::generate::{Generator, HeightTile, TILE_WIDTH};
use brick_core::glam::IVec3;
use brick_core::terrain::{BlockEdit, BlockValue, Cell, ChunkEdits, ChunkPos, TerrainEdits};
use brick_core::terrain::{cell_in_world, cell_index_in_chunk};
use brick_core::units::{CHUNK_STUDS, WORLD_HEIGHT_PLATES};
use std::cell::Cell as Memo;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

/// The height of a section in plates. A section is as wide as a chunk.
pub const SECTION_PLATES: i32 = 8;
const SECTIONS: usize = (WORLD_HEIGHT_PLATES / SECTION_PLATES) as usize;
const SECTION_CELLS: usize = (CHUNK_STUDS * CHUNK_STUDS * SECTION_PLATES) as usize;
/// This byte is not a [`BlockValue`]. It says that the player did not change the cell.
const NOT_CHANGED: u8 = 0xFF;

/// The changed cells of one section.
struct Section {
    /// A [`BlockValue`] byte or [`NOT_CHANGED`] for each cell.
    cells: Box<[u8; SECTION_CELLS]>,
    /// The number of changed cells.
    count: usize,
}

/// The changed cells of one chunk. A section has memory only if it has changes, so a
/// change and a read need the same short time for one block and for a large fill.
pub struct ChangedCells {
    sections: [Option<Section>; SECTIONS],
}

impl ChangedCells {
    fn new() -> Self {
        Self { sections: [const { None }; SECTIONS] }
    }

    /// The new content of a cell. `None` if the player did not change it.
    pub fn get(&self, index: u32) -> Option<BlockValue> {
        let index = index as usize;
        let section = self.sections[index / SECTION_CELLS].as_ref()?;
        let byte = section.cells[index % SECTION_CELLS];
        (byte != NOT_CHANGED).then_some(BlockValue(byte))
    }

    /// Sets the new content of a cell. `None`: the cell is again as generated.
    fn set(&mut self, index: u32, value: Option<BlockValue>) {
        let index = index as usize;
        let slot = &mut self.sections[index / SECTION_CELLS];
        if slot.is_none() && value.is_none() {
            return;
        }
        let section = slot.get_or_insert_with(|| Section {
            cells: Box::new([NOT_CHANGED; SECTION_CELLS]),
            count: 0,
        });
        let byte = &mut section.cells[index % SECTION_CELLS];
        let before = std::mem::replace(byte, value.map_or(NOT_CHANGED, |value| value.0));
        section.count += usize::from(value.is_some());
        section.count -= usize::from(before != NOT_CHANGED);
        if section.count == 0 {
            *slot = None;
        }
    }

    fn is_empty(&self) -> bool {
        self.sections.iter().all(Option::is_none)
    }

    /// The first y of each section that has changes, from the bottom to the top.
    pub fn section_starts(&self) -> impl Iterator<Item = i32> + '_ {
        let used = self.sections.iter().enumerate().filter(|(_, section)| section.is_some());
        used.map(|(i, _)| i as i32 * SECTION_PLATES)
    }

    /// All changed cells with their index in the chunk, in rising order.
    pub fn iter(&self) -> impl Iterator<Item = (u32, BlockValue)> + '_ {
        self.sections.iter().enumerate().flat_map(|(i, section)| {
            let cells = section.iter().flat_map(|section| section.cells.iter().enumerate());
            cells
                .filter(|(_, byte)| **byte != NOT_CHANGED)
                .map(move |(j, byte)| ((i * SECTION_CELLS + j) as u32, BlockValue(*byte)))
        })
    }
}

/// Changed cells of one chunk: their number and a box around them, with `max`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChangedGroup {
    pub count: usize,
    pub min: Cell,
    pub max: Cell,
}

/// The height of the column of a cell. The cell is in the chunk of the heights.
fn height_in(heights: &HeightTile, cell: Cell) -> i32 {
    let local = |v: i32| v.rem_euclid(CHUNK_STUDS) as usize + 1;
    heights[local(cell.z) * TILE_WIDTH + local(cell.x)].into()
}

/// A hash for chunk positions. The game reads single blocks many times in each frame, and
/// the usual hash of the standard library is slow for such small keys.
#[derive(Default)]
pub struct ChunkHasher(u64);

impl Hasher for ChunkHasher {
    fn finish(&self) -> u64 {
        // The hash map uses the lowest and the highest bits.
        self.0 ^ (self.0 >> 32)
    }
    fn write(&mut self, bytes: &[u8]) {
        bytes.iter().for_each(|byte| self.write_i32(i32::from(*byte)));
    }
    fn write_i32(&mut self, value: i32) {
        self.0 =
            (self.0.rotate_left(32) ^ u64::from(value as u32)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
}

/// A map with one entry for each chunk.
pub type ChunkMap<T> = HashMap<ChunkPos, T, BuildHasherDefault<ChunkHasher>>;

/// The blocks of the world.
pub struct Blocks {
    /// Makes the cells that the player did not change.
    pub generator: Generator,
    /// The heights of the chunks in memory.
    pub heights: ChunkMap<Box<HeightTile>>,
    changed: ChunkMap<ChangedCells>,
}

impl Blocks {
    /// A world without changes.
    pub fn new(seed: u32) -> Self {
        Self {
            generator: Generator::new(seed),
            heights: ChunkMap::default(),
            changed: ChunkMap::default(),
        }
    }

    /// The changed cells of a chunk.
    pub fn changed(&self, chunk: ChunkPos) -> Option<&ChangedCells> {
        self.changed.get(&chunk)
    }

    /// Reads many cells. It is quick when they are near each other.
    pub fn reader(&self) -> Reader<'_> {
        Reader { blocks: self, chunk: Memo::new(None), column: Memo::new(None) }
    }

    /// Sets the content of cells, in their order. Cells outside the world are ignored.
    /// The world does not keep a cell that is as generated. The result has one entry for
    /// each group of cells that follow each other in one chunk.
    pub fn set(&mut self, edits: &[BlockEdit]) -> Vec<ChangedGroup> {
        let mut groups = Vec::new();
        let chunk_of = |edit: &BlockEdit| ChunkPos::of_cell(edit.cell);
        for edits in edits.chunk_by(|a, b| chunk_of(a) == chunk_of(b)) {
            let pos = chunk_of(&edits[0]);
            let heights = self.heights.get(&pos);
            let cells = self.changed.entry(pos).or_insert_with(ChangedCells::new);
            let mut group = ChangedGroup { count: 0, min: IVec3::MAX, max: IVec3::MIN };
            for &BlockEdit { cell, value } in edits.iter().filter(|edit| cell_in_world(edit.cell)) {
                let height = heights.map_or_else(
                    || self.generator.height(cell.x, cell.z),
                    |heights| height_in(heights, cell),
                );
                let generated = self.generator.block(cell, height);
                let index = cell_index_in_chunk(cell);
                if cells.get(index).unwrap_or(generated) != value {
                    cells.set(index, (value != generated).then_some(value));
                    group.count += 1;
                    group.min = group.min.min(cell);
                    group.max = group.max.max(cell);
                }
            }
            if cells.is_empty() {
                self.changed.remove(&pos);
            }
            if group.count > 0 {
                groups.push(group);
            }
        }
        groups
    }

    /// The changed cells for the save file, in the order of the chunks.
    pub fn export(&self) -> TerrainEdits {
        let mut chunks: Vec<_> = self.changed.iter().collect();
        chunks.sort_by_key(|(pos, _)| **pos);
        let export = |(pos, cells): (&ChunkPos, &ChangedCells)| {
            let (indices, values) = cells.iter().map(|(index, value)| (index, value.0)).unzip();
            ChunkEdits { chunk: Some(*pos), indices, values }
        };
        TerrainEdits { chunks: chunks.into_iter().map(export).collect() }
    }

    /// Reads the changed cells of a save file. The file can come from the player, so
    /// cells outside the world and unknown values are ignored.
    pub fn import(&mut self, edits: &TerrainEdits) {
        self.changed.clear();
        for chunk in &edits.chunks {
            let Some(pos) = chunk.chunk else { continue };
            let mut cells = ChangedCells::new();
            for (&index, &byte) in chunk.indices.iter().zip(&chunk.values) {
                let value = BlockValue(byte);
                let known = value
                    .color()
                    .map_or(BlockValue::EMPTY, |c| BlockValue::new(c, value.is_tile()));
                if value == known && cell_in_world(ChunkPos { x: 0, z: 0 }.cell(index)) {
                    cells.set(index, Some(value));
                }
            }
            if !cells.is_empty() {
                self.changed.insert(pos, cells);
            }
        }
    }
}

/// What a [`Reader`] knows about one chunk.
#[derive(Clone, Copy)]
struct ChunkView<'a> {
    pos: ChunkPos,
    heights: Option<&'a HeightTile>,
    changed: Option<&'a ChangedCells>,
}

/// Reads cells. It keeps the last chunk and the last column.
pub struct Reader<'a> {
    blocks: &'a Blocks,
    chunk: Memo<Option<ChunkView<'a>>>,
    /// The last column (x, z) of a chunk that is not in memory, and its height.
    column: Memo<Option<(i32, i32, i32)>>,
}

impl<'a> Reader<'a> {
    fn chunk(&self, pos: ChunkPos) -> ChunkView<'a> {
        if let Some(view) = self.chunk.get().filter(|view| view.pos == pos) {
            return view;
        }
        let view = ChunkView {
            pos,
            heights: self.blocks.heights.get(&pos).map(|heights| &**heights),
            changed: self.blocks.changed.get(&pos),
        };
        self.chunk.set(Some(view));
        view
    }

    /// The generated height of the column of a cell.
    pub fn height(&self, cell: Cell) -> i32 {
        if let Some(heights) = self.chunk(ChunkPos::of_cell(cell)).heights {
            return height_in(heights, cell);
        }
        match self.column.get() {
            Some((x, z, height)) if (x, z) == (cell.x, cell.z) => height,
            _ => {
                let height = self.blocks.generator.height(cell.x, cell.z);
                self.column.set(Some((cell.x, cell.z, height)));
                height
            }
        }
    }

    /// The content of a cell before all changes.
    pub fn generated(&self, cell: Cell) -> BlockValue {
        self.blocks.generator.block(cell, self.height(cell))
    }

    /// The content of a cell. Cells outside the world are empty.
    pub fn block(&self, cell: Cell) -> BlockValue {
        if !cell_in_world(cell) {
            return BlockValue::EMPTY;
        }
        let changed = self.chunk(ChunkPos::of_cell(cell)).changed;
        changed
            .and_then(|cells| cells.get(cell_index_in_chunk(cell)))
            .unwrap_or_else(|| self.generated(cell))
    }

    /// True if the cell has no block. It is quicker than [`Reader::block`].
    pub fn is_empty(&self, cell: Cell) -> bool {
        if !cell_in_world(cell) {
            return true;
        }
        let changed = self.chunk(ChunkPos::of_cell(cell)).changed;
        match changed.and_then(|cells| cells.get(cell_index_in_chunk(cell))) {
            Some(value) => value.is_empty(),
            None => cell.y >= self.height(cell),
        }
    }

    /// True if no cell in the chunk of this cell has a change.
    pub fn chunk_is_as_generated(&self, cell: Cell) -> bool {
        self.chunk(ChunkPos::of_cell(cell)).changed.is_none()
    }
}

/// All cells from `min` to `max`, with `max`: first along x, then z, then y.
pub fn cells_between(min: Cell, max: Cell) -> impl Iterator<Item = Cell> {
    (min.y..=max.y).flat_map(move |y| {
        (min.z..=max.z).flat_map(move |z| (min.x..=max.x).map(move |x| IVec3::new(x, y, z)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use brick_core::colors::ColorId;

    const RED: BlockValue = BlockValue::new(ColorId::RED, false);

    fn edit(x: i32, y: i32, z: i32, value: BlockValue) -> BlockEdit {
        BlockEdit { cell: IVec3::new(x, y, z), value }
    }

    #[test]
    fn keeps_only_cells_that_are_not_as_generated() {
        let mut blocks = Blocks::new(3);
        let top = blocks.reader().height(IVec3::ZERO) - 1;
        let grass = blocks.reader().block(IVec3::new(0, top, 0));
        let edits = [
            edit(0, top, 0, RED),
            edit(1, top, 0, grass),
            edit(-1, 383, 0, RED),
            edit(-1, 384, 0, RED),
            edit(-1, -1, 0, RED),
        ];
        let groups = blocks.set(&edits);
        assert_eq!(groups.iter().map(|group| group.count).sum::<usize>(), 2);
        assert_eq!(blocks.reader().block(IVec3::new(0, top, 0)), RED);
        assert_eq!(blocks.reader().block(IVec3::new(-1, 383, 0)), RED);
        assert_eq!(blocks.export().chunks.len(), 2);
        // The first content again: nothing stays in memory. The edits have an order.
        blocks.set(&[edit(0, top, 0, BlockValue::EMPTY), edit(0, top, 0, grass)]);
        blocks.set(&[edit(-1, 383, 0, BlockValue::EMPTY)]);
        assert!(blocks.export().chunks.is_empty() && blocks.changed.is_empty());
    }

    #[test]
    fn sav_02_exported_cells_come_back_and_bad_data_is_ignored() {
        let mut blocks = Blocks::new(3);
        let tile = BlockValue::new(ColorId::GRAY, true);
        blocks.set(&[edit(40, 200, -3, tile), edit(33, 8, -3, BlockValue::EMPTY)]);
        let mut saved = blocks.export();
        assert_eq!(saved.chunks[0].values, [0, tile.0]);
        assert!(saved.chunks[0].indices.is_sorted());

        let mut copy = Blocks::new(3);
        copy.import(&saved);
        assert_eq!(copy.export(), saved);
        let chunk = &mut saved.chunks[0];
        chunk.indices.extend([32 * 32 * 384, u32::MAX, 7, 8, 9]);
        chunk.values.extend([1, 1, 0xFF, 0x0F, 0x10]);
        saved.chunks.push(ChunkEdits { chunk: None, indices: vec![1], values: vec![1] });
        copy.import(&saved);
        assert_eq!(copy.export(), blocks.export());
    }
}
