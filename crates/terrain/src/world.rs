//! The terrain service: it keeps the blocks and loads the chunks around the camera.
//!
//! The page has one thread, so [`Terrain::update`] does the work in small parts. It has a
//! time limit for each frame. Chunks with changed blocks come first, then the nearest
//! new chunk. A small change shows in the same frame, because the first
//! [`CHANGED_AT_ONCE`] changed chunks do not look at the time.

use crate::blocks::{Blocks, ChangedGroup, ChunkMap, Reader, cells_between};
use crate::clock;
use crate::generate::Generator;
use crate::mesh::Mesher;
use crate::scenery::{Plant, SLACK, SceneryBrick, plants, scenery};
use brick_core::glam::{DVec3, IVec3};
use brick_core::math::{Aabb, Ray};
use brick_core::pack::{BrickPack, Connector, ConnectorKind};
use brick_core::rot::Axis;
use brick_core::terrain::{BlockEdit, BlockValue, CELL_SIZE, Cell, ChunkMeshUpdate, ChunkPos};
use brick_core::terrain::{Terrain, TerrainChange, TerrainChangeReason, TerrainEdits, TerrainHit};
use brick_core::terrain::{cell_box, cell_of_point, cell_stud};
use brick_core::units::{CHUNK_STUDS, HALF_STUD, PLATE, STUD, WORLD_HEIGHT_PLATES};
use brick_core::world::{BrickId, EventCursor, World};
use std::collections::HashSet;

/// The width of a chunk in LDU.
const CHUNK_WIDTH: f64 = (CHUNK_STUDS * STUD) as f64;
/// Changed chunks that get their mesh in the same frame. A block at the corner of a
/// chunk changes the mesh of 4 chunks.
const CHANGED_AT_ONCE: usize = 4;
/// Time for the meshes of changed chunks in one frame.
const CHANGED_MS: f64 = 6.0;
/// Time for new chunks in one frame.
const LOAD_MS: f64 = 3.0;
/// The same when there is no ground near the camera: at the start and after the key H.
const LOAD_NEAR_MS: f64 = 10.0;
/// This distance is "near the camera", in LDU.
const NEAR: f64 = 3.0 * CHUNK_WIDTH;
/// The camera moves this far, in LDU, before the list of missing chunks is made again.
const CENTER_STEP: f64 = 4.0 * STUD as f64;
/// The start point is this far above the ground, in plates.
const START_ABOVE_GROUND: i32 = 12;

/// The place for which the list of missing chunks is correct.
#[derive(Clone, Copy, PartialEq)]
struct Center {
    x: i64,
    z: i64,
    distance: u32,
}

/// The generated terrain with the changes of the player.
pub struct BlockTerrain {
    blocks: Blocks,
    mesher: Mesher,
    clock: fn() -> f64,
    hidden: Option<(Cell, Cell)>,

    center: Option<Center>,
    /// Missing chunks. The nearest one is the last.
    missing: Vec<ChunkPos>,
    /// The chunks in memory and their scenery.
    loaded: ChunkMap<Vec<BrickId>>,
    /// Chunks in memory whose mesh is old.
    stale: HashSet<ChunkPos>,
    updates: Vec<ChunkMeshUpdate>,

    plants: Option<Vec<Option<Plant>>>,
    /// Tells when the world store replaced all its data.
    cursor: EventCursor,
    /// The scenery in the world store is from the world before `reset`.
    old_scenery: bool,

    changes: Vec<TerrainChange>,
    revision: u64,
}

impl BlockTerrain {
    /// A new world.
    pub fn new(seed: u32) -> Self {
        Self {
            blocks: Blocks::new(seed),
            mesher: Mesher::default(),
            clock: clock::now_ms,
            hidden: None,
            center: None,
            missing: Vec::new(),
            loaded: ChunkMap::default(),
            stale: HashSet::new(),
            updates: Vec::new(),
            plants: None,
            cursor: EventCursor::default(),
            old_scenery: false,
            changes: Vec::new(),
            revision: 0,
        }
    }

    /// Marks the chunks in memory that show the cells from `min` to `max` or that touch
    /// them.
    fn mark_stale(&mut self, min: Cell, max: Cell) {
        let border = IVec3::new(1, 0, 1);
        let (first, last) = (ChunkPos::of_cell(min - border), ChunkPos::of_cell(max + border));
        for z in first.z..=last.z {
            for x in first.x..=last.x {
                let chunk = ChunkPos { x, z };
                if self.loaded.contains_key(&chunk) {
                    self.stale.insert(chunk);
                }
            }
        }
    }

    fn make_mesh(&mut self, chunk: ChunkPos) {
        let mesh = self.mesher.mesh(&self.blocks, chunk, self.hidden);
        self.updates.push(ChunkMeshUpdate { chunk, mesh: Some(mesh) });
    }

    /// Brings the scenery of the chunk into the world store, if it is not there.
    fn add_scenery(&mut self, chunk: ChunkPos, world: &mut World) {
        let (Some(plants), Some(heights)) = (&self.plants, self.blocks.heights.get(&chunk)) else {
            return;
        };
        let bricks = scenery(&self.blocks.generator, chunk, heights, plants);
        // G-02: the player can build in a chunk before its scenery is there.
        let is_free = |brick: &SceneryBrick| {
            let mut boxes = brick.boxes.iter();
            boxes.all(|b| !hits_block(&self.blocks, &Aabb::new(b.min + SLACK, b.max - SLACK)))
        };
        let added = bricks.into_iter().filter(is_free).filter_map(|brick| {
            world.add_scenery(brick.key, brick.part, brick.color, brick.pos, brick.rot)
        });
        self.loaded.entry(chunk).or_default().extend(added.map(|brick| brick.id));
    }

    fn load(&mut self, chunk: ChunkPos, world: &mut World) {
        self.blocks.heights.insert(chunk, Box::new(self.blocks.generator.heights(chunk)));
        self.loaded.insert(chunk, Vec::new());
        self.add_scenery(chunk, world);
        self.make_mesh(chunk);
    }

    fn unload(&mut self, chunk: ChunkPos, world: &mut World) {
        for id in self.loaded.remove(&chunk).into_iter().flatten() {
            // The player can have deleted it. Then there is nothing to do.
            let _ = world.unload_scenery(id);
        }
        self.blocks.heights.remove(&chunk);
        self.stale.remove(&chunk);
        self.updates.push(ChunkMeshUpdate { chunk, mesh: None });
    }

    /// Makes the scenery of the world store agree with the chunks in memory, if the
    /// store got other data (a loaded world).
    fn sync_scenery(&mut self, world: &mut World) {
        let replaced = world.events_since(&mut self.cursor).is_none();
        if !replaced && !self.old_scenery {
            return;
        }
        let old: Vec<_> = world.bricks().filter(|brick| brick.scenery.is_some()).collect();
        if self.old_scenery {
            for id in old.into_iter().map(|brick| brick.id).collect::<Vec<_>>() {
                let _ = world.unload_scenery(id);
            }
        } else {
            // The game was in the studio, or the store has the bricks of a loaded world.
            // The store does not add a brick that is there already.
            let there: HashSet<BrickId> = old.into_iter().map(|brick| brick.id).collect();
            for ids in self.loaded.values_mut() {
                ids.retain(|id| there.contains(id));
            }
            let chunks: Vec<_> = self.loaded.keys().copied().collect();
            chunks.into_iter().for_each(|chunk| self.add_scenery(chunk, world));
        }
        self.old_scenery = false;
        // Do not read the events of this function in the next frame.
        world.events_since(&mut self.cursor);
    }

    /// Makes the list of missing chunks again after a movement of the camera, and
    /// removes chunks that are too far away.
    fn find_missing(&mut self, position: DVec3, distance: u32, world: &mut World) {
        let step = |v: f64| (v / CENTER_STEP).floor() as i64;
        let center = Center { x: step(position.x), z: step(position.z), distance };
        if self.center == Some(center) {
            return;
        }
        self.center = Some(center);
        // G-16: the player sees a circle with this radius.
        let radius = f64::from(distance) * CHUNK_WIDTH + CENTER_STEP * 1.5;
        // A chunk stays a little longer, so a small movement does not load it again.
        let keep = radius + CHUNK_WIDTH;
        let far: Vec<_> =
            self.loaded.keys().filter(|&&c| distance_to(c, position) > keep).copied().collect();
        far.into_iter().for_each(|chunk| self.unload(chunk, world));

        let middle = ChunkPos::of_cell(cell_of_point(position));
        let n = distance as i32 + 1;
        let around = (-n..=n)
            .flat_map(|dz| (-n..=n).map(move |dx| ChunkPos { x: middle.x + dx, z: middle.z + dz }));
        let mut missing: Vec<_> = around
            .filter(|chunk| !self.loaded.contains_key(chunk))
            .map(|chunk| (distance_to(chunk, position), chunk))
            .filter(|(distance, _)| *distance <= radius)
            .collect();
        missing.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.cmp(&a.1)));
        self.missing = missing.into_iter().map(|(_, chunk)| chunk).collect();
    }
}

/// The horizontal distance from a point to the nearest point of a chunk, in LDU.
fn distance_to(chunk: ChunkPos, from: DVec3) -> f64 {
    let gap = |chunk: i32, from: f64| {
        let min = f64::from(chunk) * CHUNK_WIDTH;
        (min - from).max(from - min - CHUNK_WIDTH).max(0.0)
    };
    let (x, z) = (gap(chunk.x, from.x), gap(chunk.z, from.z));
    (x * x + z * z).sqrt()
}

/// True when a block overlaps the box.
fn hits_block(blocks: &Blocks, bounds: &Aabb) -> bool {
    // A box that only touches a block does not overlap it.
    let slack = DVec3::splat(1e-6);
    let (min, max) = (cell_of_point(bounds.min + slack), cell_of_point(bounds.max - slack));
    let (min, max) = (min.with_y(min.y.max(0)), max.with_y(max.y.min(WORLD_HEIGHT_PLATES - 1)));
    let reader = blocks.reader();
    cells_between(min, max).any(|cell| !reader.is_empty(cell))
}

/// Adds the connectors of one column between the cells `low` and `high`.
fn column_connectors(
    reader: &Reader,
    column: Cell,
    (low, high): (i32, i32),
    bounds: &Aabb,
    out: &mut Vec<Connector>,
) {
    let mut add = |kind, pos: IVec3, dir| {
        if bounds.contains(pos.as_dvec3()) {
            out.push(Connector { kind, pos, dir });
        }
    };
    for y in low..=high {
        let cell = IVec3::new(column.x, y, column.z);
        if reader.is_empty(cell) {
            continue;
        }
        if reader.is_empty(cell + IVec3::Y) && !reader.block(cell).is_tile() {
            add(ConnectorKind::Stud, cell_stud(cell), Axis::PY);
        }
        // Nothing can hang below the bottom of the world (G-17).
        if y > 0 && reader.is_empty(cell - IVec3::Y) {
            let socket = cell * CELL_SIZE + IVec3::new(HALF_STUD, 0, HALF_STUD);
            add(ConnectorKind::Socket, socket, Axis::NY);
        }
    }
}

impl Terrain for BlockTerrain {
    fn seed(&self) -> u32 {
        self.blocks.generator.seed()
    }

    fn chunk_count(&self) -> usize {
        self.loaded.len()
    }

    fn start_point(&self) -> DVec3 {
        let ground = self.blocks.generator.height(0, 0);
        DVec3::new(0.0, f64::from((ground + START_ABOVE_GROUND) * PLATE), 0.0)
    }

    fn block(&self, cell: Cell) -> BlockValue {
        self.blocks.reader().block(cell)
    }

    fn set_blocks(&mut self, edits: &[BlockEdit], reason: TerrainChangeReason) {
        let groups = self.blocks.set(edits);
        let Some(&first) = groups.first() else { return };
        let mut all = ChangedGroup { count: 0, ..first };
        for group in &groups {
            self.mark_stale(group.min, group.max);
            all.count += group.count;
            all.min = all.min.min(group.min);
            all.max = all.max.max(group.max);
        }
        let bounds = Aabb::new(cell_box(all.min).min, cell_box(all.max).max);
        self.changes.push(TerrainChange { reason, count: all.count, bounds });
        self.revision += 1;
    }

    fn hide_box(&mut self, hidden: Option<(Cell, Cell)>) {
        let hidden = hidden.map(|(a, b)| (a.min(b), a.max(b)));
        if hidden == self.hidden {
            return;
        }
        let before = std::mem::replace(&mut self.hidden, hidden);
        // The part of a box that a chunk shows, with the cells that touch the chunk.
        let part = |hidden: Option<(Cell, Cell)>, chunk: ChunkPos| {
            let corner = chunk.cell(0);
            let (min, max) = hidden?;
            let min = min.max(corner - IVec3::new(1, 0, 1));
            let max = max.min(corner + IVec3::new(CHUNK_STUDS, WORLD_HEIGHT_PLATES, CHUNK_STUDS));
            min.cmple(max).all().then_some((min, max))
        };
        let other = self.loaded.keys().filter(|&&c| part(before, c) != part(hidden, c));
        self.stale.extend(other);
    }

    fn raycast(&self, ray: &Ray, max_distance: f64) -> Option<TerrainHit> {
        let dir = ray.dir.normalize_or_zero();
        if dir == DVec3::ZERO {
            return None;
        }
        let reader = self.blocks.reader();
        let size = CELL_SIZE.as_dvec3();
        let mut cell = cell_of_point(ray.origin);
        let step = dir.signum().as_ivec3();
        // The distance along the ray to the next cell border of each axis.
        let mut next = DVec3::INFINITY;
        let mut delta = DVec3::INFINITY;
        for i in 0..3 {
            if dir[i] != 0.0 {
                let border = f64::from(cell[i] + i32::from(dir[i] > 0.0)) * size[i];
                next[i] = (border - ray.origin[i]) / dir[i];
                delta[i] = size[i] / dir[i].abs();
            }
        }
        // A ray that starts in a block hits that block.
        let (mut distance, mut face) = (0.0, Axis::nearest(-dir));
        while distance <= max_distance {
            if !reader.is_empty(cell) {
                let point = ray.origin + dir * distance;
                return Some(TerrainHit { cell, face, point, distance });
            }
            let away = (step.y > 0 && cell.y >= WORLD_HEIGHT_PLATES) || (step.y < 0 && cell.y < 0);
            if away {
                return None;
            }
            let axis = (0..3).min_by(|&a, &b| next[a].total_cmp(&next[b])).unwrap_or(0);
            distance = next[axis];
            next[axis] += delta[axis];
            cell[axis] += step[axis];
            let mut out = DVec3::ZERO;
            out[axis] = -f64::from(step[axis]);
            face = Axis::nearest(out);
        }
        None
    }

    fn box_hits_terrain(&self, bounds: &Aabb) -> bool {
        hits_block(&self.blocks, bounds)
    }

    fn connectors(&self, bounds: &Aabb, out: &mut Vec<Connector>) {
        let reader = self.blocks.reader();
        let min = cell_of_point(bounds.min) - IVec3::ONE;
        let max = cell_of_point(bounds.max) + IVec3::ONE;
        let (low, high) = (min.y.max(0), max.y.min(WORLD_HEIGHT_PLATES - 1));
        for z in min.z..=max.z {
            for x in min.x..=max.x {
                let column = IVec3::new(x, 0, z);
                // Generated ground has only the stud at its top.
                let range = if reader.chunk_is_as_generated(column) {
                    let top = reader.height(column) - 1;
                    (low.max(top), high.min(top))
                } else {
                    (low, high)
                };
                column_connectors(&reader, column, range, bounds, out);
            }
        }
    }

    fn update(
        &mut self,
        center: DVec3,
        render_distance_chunks: u32,
        world: &mut World,
        pack: &BrickPack,
    ) {
        let start = (self.clock)();
        self.plants.get_or_insert_with(|| plants(pack));
        self.sync_scenery(world);
        self.find_missing(center, render_distance_chunks, world);

        if !self.stale.is_empty() {
            let mut stale: Vec<_> =
                self.stale.iter().map(|&chunk| (distance_to(chunk, center), chunk)).collect();
            stale.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            for (i, (_, chunk)) in stale.into_iter().enumerate() {
                if i >= CHANGED_AT_ONCE && (self.clock)() - start >= CHANGED_MS {
                    return;
                }
                self.stale.remove(&chunk);
                self.make_mesh(chunk);
            }
        }
        // At least one new chunk in each frame, also on a slow computer.
        while let Some(chunk) = self.missing.pop() {
            self.load(chunk, world);
            let near = self.missing.last().is_some_and(|&next| distance_to(next, center) < NEAR);
            let limit = if near { LOAD_NEAR_MS } else { LOAD_MS };
            if (self.clock)() - start >= limit {
                break;
            }
        }
    }

    fn take_chunk_meshes(&mut self) -> Vec<ChunkMeshUpdate> {
        std::mem::take(&mut self.updates)
    }

    fn changes(&self) -> &[TerrainChange] {
        &self.changes
    }

    fn revision(&self) -> u64 {
        self.revision
    }

    fn end_frame(&mut self) {
        self.changes.clear();
    }

    fn export_edits(&self) -> TerrainEdits {
        self.blocks.export()
    }

    fn reset(&mut self, seed: u32, edits: &TerrainEdits) {
        self.blocks.generator = Generator::new(seed);
        self.blocks.heights.clear();
        self.blocks.import(edits);
        let chunks = self.loaded.drain().map(|(chunk, _)| ChunkMeshUpdate { chunk, mesh: None });
        self.updates.extend(chunks);
        self.stale.clear();
        self.missing.clear();
        self.center = None;
        self.hidden = None;
        self.old_scenery = true;
        self.changes.clear();
        self.revision += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenery::tests::pack_with_plants;
    use brick_core::colors::ColorId;
    use brick_core::world::{Brick, WorldSnapshot};
    use brick_fixtures::FlatTerrain;

    const RED: BlockValue = BlockValue::new(ColorId::RED, false);
    /// The ground of the start area.
    const TOP: i32 = FlatTerrain::GROUND - 1;

    struct Test {
        terrain: BlockTerrain,
        world: World,
        pack: BrickPack,
    }

    impl Test {
        fn new() -> Self {
            Self { terrain: BlockTerrain::new(7), world: World::new(), pack: pack_with_plants() }
        }

        /// One frame of the game loop, in studs. Gives the mesh updates.
        fn frame(&mut self, x: i32, z: i32, distance: u32) -> Vec<ChunkMeshUpdate> {
            let camera = IVec3::new(x * STUD, 1000, z * STUD).as_dvec3();
            self.terrain.update(camera, distance, &mut self.world, &self.pack);
            let updates = self.terrain.take_chunk_meshes();
            self.world.end_frame();
            self.terrain.end_frame();
            updates
        }

        /// Frames until all chunks are there.
        fn settle(&mut self, x: i32, z: i32, distance: u32) -> Vec<ChunkMeshUpdate> {
            let mut all = Vec::new();
            loop {
                let updates = self.frame(x, z, distance);
                if updates.is_empty() {
                    return all;
                }
                all.extend(updates);
            }
        }

        fn set(&mut self, edits: &[(IVec3, BlockValue)]) {
            let edits: Vec<_> =
                edits.iter().map(|&(cell, value)| BlockEdit { cell, value }).collect();
            self.terrain.set_blocks(&edits, TerrainChangeReason::Place);
        }

        fn scenery(&self) -> Vec<Brick> {
            let mut bricks: Vec<_> = self.world.bricks().copied().collect();
            bricks.retain(|brick| brick.scenery.is_some());
            bricks.sort_by_key(|brick| brick.scenery);
            bricks
        }
    }

    #[test]
    fn wld_02_loads_a_circle_of_chunks_with_the_nearest_first_and_unloads_far_ones() {
        let mut test = Test::new();
        // A computer that is so slow that each frame does only the smallest work.
        test.terrain.clock = {
            use std::sync::atomic::{AtomicU32, Ordering};
            static TIME: AtomicU32 = AtomicU32::new(0);
            || f64::from(TIME.fetch_add(1, Ordering::Relaxed)) * 100.0
        };
        let first = test.frame(16, 16, 4);
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].chunk, ChunkPos { x: 0, z: 0 });
        test.settle(16, 16, 4);
        let count = test.terrain.chunk_count();
        assert!((57..=81).contains(&count), "{count}");
        // Each point in the circle has a chunk.
        for i in 0..360 {
            let angle = f64::from(i).to_radians();
            let studs = IVec3::new(
                (16.0 + 127.0 * angle.cos()) as i32,
                0,
                (16.0 + 127.0 * angle.sin()) as i32,
            );
            assert!(test.terrain.loaded.contains_key(&ChunkPos::of_cell(studs)));
        }
        // A small movement forward and back loads nothing two times.
        test.settle(20, 16, 4);
        assert!(test.settle(16, 16, 4).is_empty());
        let updates = test.settle(5000, 5000, 2);
        assert_eq!(updates.iter().filter(|update| update.mesh.is_none()).count(), {
            count + updates.iter().filter(|u| u.mesh.is_some()).count() - test.terrain.chunk_count()
        });
        assert_eq!(test.terrain.blocks.heights.len(), test.terrain.chunk_count());
    }

    #[test]
    fn a_changed_block_shows_in_the_same_frame_also_in_the_chunks_beside_it() {
        let mut test = Test::new();
        test.settle(0, 0, 2);
        test.set(&[(IVec3::new(0, TOP + 1, 0), RED)]);
        assert_eq!(test.terrain.changes().len(), 1);
        let mut chunks: Vec<_> = test.frame(0, 0, 2).iter().map(|update| update.chunk).collect();
        chunks.sort();
        assert_eq!(chunks, [(-1, -1), (-1, 0), (0, -1), (0, 0)].map(|(x, z)| ChunkPos { x, z }));
        test.set(&[(IVec3::new(9, TOP + 1, 9), RED)]);
        assert_eq!(test.frame(0, 0, 2).len(), 1);
        // No change, no work.
        test.set(&[(IVec3::new(9, TOP + 1, 9), RED), (IVec3::new(9, 999, 9), RED)]);
        assert!(test.terrain.changes().is_empty());
        assert_eq!(test.terrain.revision(), 2);
        assert!(test.frame(0, 0, 2).is_empty());
    }

    #[test]
    fn c_09_hidden_blocks_change_only_the_meshes() {
        let mut test = Test::new();
        test.settle(0, 0, 2);
        let (min, max) = (IVec3::new(3, TOP - 2, 3), IVec3::new(6, TOP, 40));
        test.terrain.hide_box(Some((max, min)));
        let hole = test.frame(0, 0, 2);
        assert_eq!(hole.len(), 2, "two chunks show the box");
        assert_eq!(test.terrain.block(min), test.terrain.blocks.reader().generated(min));
        assert!(!test.terrain.block(min).is_empty());
        assert_eq!((test.terrain.revision(), test.terrain.changes().len()), (0, 0));
        // A larger box makes only the chunks again that show the new part.
        test.terrain.hide_box(Some((min, max + IVec3::Z)));
        assert_eq!(test.frame(0, 0, 2).len(), 1);
        test.terrain.hide_box(Some((min, max)));
        test.frame(0, 0, 2);
        test.terrain.hide_box(None);
        let full = test.frame(0, 0, 2);
        assert_eq!(full.len(), 2);

        // The hole looks the same as after the deletion.
        let cells: Vec<_> = cells_between(min, max).map(|cell| (cell, BlockValue::EMPTY)).collect();
        test.set(&cells);
        let deleted = test.frame(0, 0, 2);
        let mesh = |updates: &[ChunkMeshUpdate]| {
            updates.iter().find(|u| u.chunk == ChunkPos { x: 0, z: 0 }).unwrap().mesh.clone()
        };
        assert_eq!(mesh(&deleted), mesh(&hole));
        assert_ne!(mesh(&deleted), mesh(&full));
    }

    #[test]
    fn wld_05_deleted_and_painted_scenery_stays_changed() {
        let mut test = Test::new();
        test.settle(200, 200, 3);
        let before = test.scenery();
        assert!(before.len() > 20);
        test.world.remove_brick(before[0].id).unwrap();
        test.world.paint_brick(before[1].id, ColorId::GRAY).unwrap();

        test.settle(9000, 9000, 2);
        assert!(
            test.scenery().iter().all(|brick| before.iter().all(|b| b.scenery != brick.scenery))
        );
        test.settle(200, 200, 3);
        let after = test.scenery();
        let find = |key| after.iter().find(|brick| brick.scenery == key);
        assert_eq!(find(before[0].scenery), None);
        assert_eq!(find(before[1].scenery).unwrap().color, ColorId::GRAY);
        assert_eq!(find(before[2].scenery).unwrap().pos, before[2].pos);

        // A saved world keeps it also.
        let saved: WorldSnapshot = test.world.snapshot();
        let mut copy = Test::new();
        copy.settle(200, 200, 3);
        copy.world.load(&saved).unwrap();
        copy.terrain.reset(7, &TerrainEdits::default());
        copy.settle(200, 200, 3);
        let keys = |bricks: &[Brick]| {
            bricks.iter().map(|b| (b.scenery, b.color, b.pos)).collect::<Vec<_>>()
        };
        assert_eq!(copy.scenery().len(), copy.world.bricks().count());
        let there = keys(&copy.scenery());
        assert!(there.contains(&(before[1].scenery, ColorId::GRAY, before[1].pos)));
        assert!(there.iter().all(|(key, ..)| *key != before[0].scenery));
    }

    #[test]
    fn g_02_scenery_does_not_go_into_blocks_that_were_there_before_it() {
        let mut test = Test::new();
        test.settle(200, 200, 2);
        let brick = test.scenery()[0];
        // A new world in which the player builds before the chunk loads.
        let mut early = Test::new();
        let cell = cell_of_point(brick.pos.as_dvec3() - DVec3::Y * 4.0);
        early.set(&[(cell, RED)]);
        early.settle(200, 200, 2);
        assert_eq!(early.scenery().len(), test.scenery().len() - 1);
        assert!(early.scenery().iter().all(|other| other.scenery != brick.scenery));
    }

    #[test]
    fn scenery_is_correct_after_the_studio_and_after_new_data_in_the_store() {
        let mut test = Test::new();
        test.settle(200, 200, 3);
        let before = test.scenery();
        // OBJ-02: the terrain gets no update in the studio.
        (0..5).for_each(|_| test.world.end_frame());
        test.frame(200, 200, 3);
        assert_eq!(test.scenery(), before);
        // New data in the store without a reset of the terrain.
        test.world.load(&WorldSnapshot::default()).unwrap();
        test.frame(200, 200, 3);
        assert_eq!(test.scenery().len(), before.len());
        // All scenery goes away with its chunks.
        test.settle(9000, 9000, 2);
        assert!(test.scenery().iter().all(|brick| brick.pos.x > 8000 * STUD));
        // A different world has different scenery, also if only the terrain changes.
        test.terrain.reset(8, &TerrainEdits::default());
        test.settle(200, 200, 3);
        let other = test.scenery();
        assert!(!other.is_empty());
        assert_ne!(other[0].pos, before[0].pos);
    }

    #[test]
    fn g_06_sav_02_a_reset_gives_the_same_world_again() {
        let mut test = Test::new();
        test.settle(0, 0, 2);
        test.set(&[(IVec3::new(5, 200, 5), RED), (IVec3::new(-900, 0, 5), BlockValue::EMPTY)]);
        let edits = test.terrain.export_edits();
        let mut copy = BlockTerrain::new(1);
        copy.reset(7, &edits);
        assert_eq!((copy.seed(), copy.export_edits()), (7, edits));
        for i in 0..500 {
            let cell = IVec3::new(i * 13 - 900, i % 130, i * 7);
            assert_eq!(copy.block(cell), test.terrain.block(cell));
        }
        assert_eq!(copy.block(IVec3::new(5, 200, 5)), RED);
        copy.take_chunk_meshes();
        // The meshes of the old world go away.
        test.terrain.reset(9, &TerrainEdits::default());
        let updates = test.terrain.take_chunk_meshes();
        assert!(!updates.is_empty() && updates.iter().all(|update| update.mesh.is_none()));
    }

    #[test]
    fn g_28_the_start_point_is_above_the_flat_start_area() {
        let terrain = BlockTerrain::new(3);
        assert_eq!(terrain.start_point(), FlatTerrain::new(3).start_point());
    }

    #[test]
    fn rays_boxes_and_connectors_agree_with_the_flat_terrain() {
        // The start area is as flat as the terrain of the fixtures.
        let mut real = BlockTerrain::new(5);
        let mut flat = FlatTerrain::new(5);
        let tile = BlockValue::new(ColorId::GRAY, true);
        let edits = [
            (IVec3::new(2, TOP, 2), tile),
            (IVec3::new(-3, TOP, 1), BlockValue::EMPTY),
            (IVec3::new(-3, TOP + 4, 1), RED),
            (IVec3::new(4, TOP + 2, -4), RED),
            (IVec3::new(4, TOP + 3, -4), tile),
        ]
        .map(|(cell, value)| BlockEdit { cell, value });
        real.set_blocks(&edits, TerrainChangeReason::Place);
        flat.set_blocks(&edits, TerrainChangeReason::Place);
        let ground = f64::from((TOP + 1) * PLATE);
        let mut hits = 0;
        for i in 0..800 {
            let turn = f64::from(i) * 0.7;
            let origin = DVec3::new(turn.sin() * 90.0, ground + 90.0 * (turn * 0.37).sin(), 33.0);
            let dir = DVec3::new(turn.cos(), (turn * 1.3).sin() * 0.5, (turn * 0.9).sin());
            let ray = Ray { origin, dir: dir.normalize() };
            let (a, b) = (real.raycast(&ray, 380.0), flat.raycast(&ray, 380.0));
            assert_eq!(a.map(|h| (h.cell, h.face)), b.map(|h| (h.cell, h.face)));
            hits += usize::from(a.is_some());
            let size = DVec3::new(30.0, 9.0, 21.0);
            let bounds = Aabb::new(origin - size, origin + size);
            assert_eq!(real.box_hits_terrain(&bounds), flat.box_hits_terrain(&bounds));
            let (mut a, mut b) = (Vec::new(), Vec::new());
            real.connectors(&bounds, &mut a);
            flat.connectors(&bounds, &mut b);
            let key = |c: &Connector| (c.pos.to_array(), c.kind == ConnectorKind::Stud);
            a.sort_by_key(key);
            b.sort_by_key(key);
            assert_eq!(a, b);
        }
        assert!(hits > 300);
        // A ray that goes up ends at the top of the world.
        let up = Ray { origin: DVec3::new(0.0, 4000.0, 0.0), dir: DVec3::Y };
        assert!(real.raycast(&up, f64::MAX).is_none());
    }

    #[test]
    fn g_17_nothing_connects_to_the_bottom_of_the_world() {
        let terrain = BlockTerrain::new(5);
        let mut found = Vec::new();
        let bounds = Aabb::new(DVec3::new(0.0, -50.0, 0.0), DVec3::new(100.0, 50.0, 100.0));
        terrain.connectors(&bounds, &mut found);
        assert!(found.is_empty());
    }
}
