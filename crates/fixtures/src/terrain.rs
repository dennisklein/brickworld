//! A flat terrain for tests and dev mode.

use brick_core::colors::ColorId;
use brick_core::glam::{DVec3, IVec3};
use brick_core::math::{Aabb, Ray};
use brick_core::pack::{BrickPack, Connector, ConnectorKind};
use brick_core::render::TerrainChunkMesh;
use brick_core::rot::Axis;
use brick_core::terrain::{BlockEdit, BlockValue, Cell, ChunkEdits, ChunkMeshUpdate, ChunkPos};
use brick_core::terrain::{CELL_SIZE, Terrain, TerrainChange, TerrainChangeReason, TerrainEdits};
use brick_core::terrain::{TerrainHit, cell_box, cell_in_world, cell_index_in_chunk};
use brick_core::terrain::{cell_of_point, cell_stud};
use brick_core::units::{CHUNK_STUDS, GROUND_LEVEL_PLATES, HALF_STUD, PLATE};
use brick_core::world::World;
use std::collections::{BTreeMap, BTreeSet};

/// A world that is full of green blocks below the ground level and empty above it.
/// It keeps the changes of `set_blocks`, and it obeys the full [`Terrain`] contract
/// except for these things: it has no scenery, it does not hide blocks during a delete
/// drag, and its meshes are rough (the top of the ground, and a box for each block that
/// was put above or into it).
pub struct FlatTerrain {
    seed: u32,
    /// Changed cells, by chunk and by index in the chunk.
    edits: BTreeMap<ChunkPos, BTreeMap<u32, BlockValue>>,
    /// Chunks that have a mesh in the renderer.
    shown: BTreeSet<ChunkPos>,
    /// Shown chunks whose mesh is old.
    stale: BTreeSet<ChunkPos>,
    updates: Vec<ChunkMeshUpdate>,
    changes: Vec<TerrainChange>,
    revision: u64,
}

impl FlatTerrain {
    /// The number of plate layers that are full of blocks.
    pub const GROUND: i32 = GROUND_LEVEL_PLATES;
    /// The color of the ground.
    pub const COLOR: ColorId = ColorId::GRASS_GREEN;

    /// A flat world without changes.
    pub fn new(seed: u32) -> Self {
        Self {
            seed,
            edits: BTreeMap::new(),
            shown: BTreeSet::new(),
            stale: BTreeSet::new(),
            updates: Vec::new(),
            changes: Vec::new(),
            revision: 0,
        }
    }

    fn base(cell: Cell) -> BlockValue {
        if (0..Self::GROUND).contains(&cell.y) {
            BlockValue::new(Self::COLOR, false)
        } else {
            BlockValue::EMPTY
        }
    }

    fn mesh(&self, chunk: ChunkPos) -> TerrainChunkMesh {
        let origin = ChunkPos::cell(chunk, 0) * CELL_SIZE;
        let mut mesh = TerrainChunkMesh { origin: origin.as_dvec3(), ..Default::default() };
        let top = Self::GROUND - 1;
        let edits = self.edits.get(&chunk);
        let mut add = |cell_min: IVec3, cell_max: IVec3, value: BlockValue, faces: &[Axis]| {
            let (min, max) = (cell_min * CELL_SIZE - origin, cell_max * CELL_SIZE - origin);
            let color = value.color().unwrap_or(Self::COLOR).index();
            for &face in faces {
                let n = face.vector();
                let axis = (0..3).find(|&i| n[i] != 0).unwrap_or(1);
                let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
                let side = if n[axis] > 0 { max[axis] } else { min[axis] };
                let first = (mesh.positions.len() / 3) as u32;
                for (a, b) in
                    [(min[u], min[v]), (max[u], min[v]), (max[u], max[v]), (min[u], max[v])]
                {
                    let mut p = [0.0f32; 3];
                    (p[axis], p[u], p[v]) = (side as f32, a as f32, b as f32);
                    mesh.positions.extend(p);
                    mesh.normals.extend([n.x as i8, n.y as i8, n.z as i8]);
                    mesh.colors.push(color);
                    mesh.flags.push(0);
                    mesh.shades.push(0);
                }
                let order = if n[axis] > 0 { [0, 1, 2, 0, 2, 3] } else { [0, 2, 1, 0, 3, 2] };
                mesh.indices.extend(order.map(|i| first + i));
            }
        };
        let ground = BlockValue::new(Self::COLOR, false);
        let low = ChunkPos::cell(chunk, 0);
        match edits {
            // No change: the top of the ground is one large face.
            None => {
                let high = low + IVec3::new(CHUNK_STUDS, top + 1, CHUNK_STUDS);
                add(IVec3::new(low.x, top, low.z), high, ground, &[Axis::PY]);
            }
            Some(edits) => {
                for dz in 0..CHUNK_STUDS {
                    for dx in 0..CHUNK_STUDS {
                        let cell = low + IVec3::new(dx, top, dz);
                        if !edits.contains_key(&cell_index_in_chunk(cell)) {
                            add(cell, cell + IVec3::ONE, ground, &[Axis::PY]);
                        }
                    }
                }
                for (&index, &value) in edits.iter().filter(|(_, value)| !value.is_empty()) {
                    let cell = ChunkPos::cell(chunk, index);
                    add(cell, cell + IVec3::ONE, value, &Axis::ALL);
                }
            }
        }
        mesh
    }
}

impl Terrain for FlatTerrain {
    fn seed(&self) -> u32 {
        self.seed
    }

    fn chunk_count(&self) -> usize {
        self.shown.len()
    }

    fn start_point(&self) -> DVec3 {
        DVec3::new(0.0, ((Self::GROUND + 12) * PLATE) as f64, 0.0)
    }

    fn block(&self, cell: Cell) -> BlockValue {
        if !cell_in_world(cell) {
            return BlockValue::EMPTY;
        }
        let edits = self.edits.get(&ChunkPos::of_cell(cell));
        let edit = edits.and_then(|chunk| chunk.get(&cell_index_in_chunk(cell)));
        edit.copied().unwrap_or_else(|| Self::base(cell))
    }

    fn set_blocks(&mut self, edits: &[BlockEdit], reason: TerrainChangeReason) {
        let mut bounds: Option<Aabb> = None;
        let mut count = 0;
        for edit in edits.iter().filter(|edit| cell_in_world(edit.cell)) {
            if self.block(edit.cell) == edit.value {
                continue;
            }
            let chunk = ChunkPos::of_cell(edit.cell);
            let index = cell_index_in_chunk(edit.cell);
            let cells = self.edits.entry(chunk).or_default();
            if edit.value == Self::base(edit.cell) {
                cells.remove(&index);
            } else {
                cells.insert(index, edit.value);
            }
            if cells.is_empty() {
                self.edits.remove(&chunk);
            }
            if self.shown.contains(&chunk) {
                self.stale.insert(chunk);
            }
            let cell = cell_box(edit.cell);
            bounds =
                Some(bounds.map_or(cell, |b| Aabb::new(b.min.min(cell.min), b.max.max(cell.max))));
            count += 1;
        }
        if let Some(bounds) = bounds {
            self.changes.push(TerrainChange { reason, count, bounds });
            self.revision += 1;
        }
    }

    fn hide_box(&mut self, _hidden: Option<(Cell, Cell)>) {}

    fn raycast(&self, ray: &Ray, max_distance: f64) -> Option<TerrainHit> {
        let dir = ray.dir.normalize_or_zero();
        if dir == DVec3::ZERO {
            return None;
        }
        let size = CELL_SIZE.as_dvec3();
        let mut cell = cell_of_point(ray.origin);
        let step = dir.signum().as_ivec3();
        // The distance along the ray to the next cell border of each axis.
        let mut next = DVec3::INFINITY;
        let mut delta = DVec3::INFINITY;
        for i in 0..3 {
            if dir[i] != 0.0 {
                let border = (cell[i] + i32::from(dir[i] > 0.0)) as f64 * size[i];
                next[i] = (border - ray.origin[i]) / dir[i];
                delta[i] = size[i] / dir[i].abs();
            }
        }
        let (mut distance, mut face) = (0.0, Axis::nearest(-dir));
        while distance <= max_distance {
            if !self.block(cell).is_empty() {
                return Some(TerrainHit {
                    cell,
                    face,
                    point: ray.origin + dir * distance,
                    distance,
                });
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
        // A box that only touches a block does not overlap it.
        let slack = DVec3::splat(1e-6);
        let (min, max) = (cell_of_point(bounds.min + slack), cell_of_point(bounds.max - slack));
        cells(min, max).any(|cell| !self.block(cell).is_empty())
    }

    fn connectors(&self, bounds: &Aabb, out: &mut Vec<Connector>) {
        let (min, max) =
            (cell_of_point(bounds.min) - IVec3::ONE, cell_of_point(bounds.max) + IVec3::ONE);
        for cell in cells(min, max) {
            let value = self.block(cell);
            if value.is_empty() {
                continue;
            }
            let stud = cell_stud(cell);
            if !value.is_tile()
                && self.block(cell + IVec3::Y).is_empty()
                && bounds.contains(stud.as_dvec3())
            {
                out.push(Connector { kind: ConnectorKind::Stud, pos: stud, dir: Axis::PY });
            }
            let socket = cell * CELL_SIZE + IVec3::new(HALF_STUD, 0, HALF_STUD);
            if self.block(cell - IVec3::Y).is_empty() && bounds.contains(socket.as_dvec3()) {
                out.push(Connector { kind: ConnectorKind::Socket, pos: socket, dir: Axis::NY });
            }
        }
    }

    fn update(&mut self, center: DVec3, distance: u32, _world: &mut World, _pack: &BrickPack) {
        let middle = ChunkPos::of_cell(cell_of_point(center));
        let d = distance as i32;
        let wanted: BTreeSet<ChunkPos> = (-d..=d)
            .flat_map(|dz| (-d..=d).map(move |dx| ChunkPos { x: middle.x + dx, z: middle.z + dz }))
            .collect();
        for &chunk in self.shown.difference(&wanted) {
            self.updates.push(ChunkMeshUpdate { chunk, mesh: None });
        }
        let fresh: Vec<ChunkPos> = wanted.difference(&self.shown).copied().collect();
        let stale = std::mem::take(&mut self.stale);
        for chunk in
            fresh.into_iter().chain(stale.into_iter().filter(|chunk| wanted.contains(chunk)))
        {
            let mesh = Some(self.mesh(chunk));
            self.updates.push(ChunkMeshUpdate { chunk, mesh });
        }
        self.shown = wanted;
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
        let chunk = |(&chunk, cells): (&ChunkPos, &BTreeMap<u32, BlockValue>)| ChunkEdits {
            chunk: Some(chunk),
            indices: cells.keys().copied().collect(),
            values: cells.values().map(|value| value.0).collect(),
        };
        TerrainEdits { chunks: self.edits.iter().map(chunk).collect() }
    }

    fn reset(&mut self, seed: u32, edits: &TerrainEdits) {
        self.seed = seed;
        self.edits.clear();
        for chunk in &edits.chunks {
            let Some(pos) = chunk.chunk else { continue };
            let cells = chunk.indices.iter().zip(&chunk.values);
            let cells: BTreeMap<u32, BlockValue> = cells
                .filter(|&(&index, _)| cell_in_world(pos.cell(index)))
                .map(|(&index, &value)| (index, BlockValue(value)))
                .collect();
            if !cells.is_empty() {
                self.edits.insert(pos, cells);
            }
        }
        // All meshes are made again.
        for &chunk in &self.shown {
            self.updates.push(ChunkMeshUpdate { chunk, mesh: None });
        }
        self.shown.clear();
        self.stale.clear();
        self.changes.clear();
        self.revision += 1;
    }
}

/// All cells from `min` to `max`, with `max`.
fn cells(min: Cell, max: Cell) -> impl Iterator<Item = Cell> {
    (min.y..=max.y).flat_map(move |y| {
        (min.z..=max.z).flat_map(move |z| (min.x..=max.x).map(move |x| IVec3::new(x, y, z)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use brick_core::units::STUD;

    const TOP: i32 = FlatTerrain::GROUND - 1;

    fn block(color: ColorId) -> BlockValue {
        BlockValue::new(color, false)
    }

    #[test]
    fn is_full_below_the_ground_level_and_keeps_changes() {
        let mut terrain = FlatTerrain::new(7);
        assert_eq!(terrain.block(IVec3::new(5, TOP, -3)), block(FlatTerrain::COLOR));
        assert!(terrain.block(IVec3::new(5, TOP + 1, -3)).is_empty());
        assert!(terrain.block(IVec3::new(0, -1, 0)).is_empty());

        let above = IVec3::new(-40, TOP + 1, 2);
        let edits = [
            BlockEdit { cell: above, value: block(ColorId::RED) },
            BlockEdit { cell: IVec3::new(0, TOP, 0), value: BlockValue::EMPTY },
            BlockEdit { cell: IVec3::new(0, 9999, 0), value: block(ColorId::RED) },
            BlockEdit { cell: IVec3::new(1, TOP, 0), value: block(FlatTerrain::COLOR) },
        ];
        terrain.set_blocks(&edits, TerrainChangeReason::Place);
        assert_eq!(terrain.block(above), block(ColorId::RED));
        assert!(terrain.block(IVec3::new(0, TOP, 0)).is_empty());
        assert_eq!(terrain.changes().len(), 1);
        assert_eq!((terrain.changes()[0].count, terrain.revision()), (2, 1));
        terrain.end_frame();
        assert!(terrain.changes().is_empty());

        // The save data gives the same world again.
        let saved = terrain.export_edits();
        assert_eq!(saved.chunks.len(), 2);
        let mut copy = FlatTerrain::new(0);
        copy.reset(7, &saved);
        assert_eq!((copy.seed(), copy.export_edits()), (7, saved));
        // A cell that gets its first value again is not a change.
        terrain.set_blocks(
            &[BlockEdit { cell: above, value: BlockValue::EMPTY }],
            TerrainChangeReason::Dig,
        );
        assert_eq!(terrain.export_edits().chunks.len(), 1);
    }

    #[test]
    fn a_ray_hits_the_first_block_and_gives_its_face() {
        let mut terrain = FlatTerrain::new(0);
        let ground = (FlatTerrain::GROUND * PLATE) as f64;
        let origin = DVec3::new(30.0, ground + 80.0, 50.0);
        let hit = terrain.raycast(&Ray { origin, dir: DVec3::NEG_Y }, 1000.0).unwrap();
        assert_eq!((hit.cell, hit.face), (IVec3::new(1, TOP, 2), Axis::PY));
        assert!((hit.distance - 80.0).abs() < 1e-9 && (hit.point.y - ground).abs() < 1e-9);
        assert!(terrain.raycast(&Ray { origin, dir: DVec3::NEG_Y }, 79.0).is_none());
        assert!(terrain.raycast(&Ray { origin, dir: DVec3::Y }, 1e5).is_none());

        // A wall of one block: the ray along +X hits its -X face.
        let wall = IVec3::new(6, TOP + 1, 2);
        terrain.set_blocks(
            &[BlockEdit { cell: wall, value: block(ColorId::GRAY) }],
            TerrainChangeReason::Place,
        );
        let origin = DVec3::new(30.0, ground + 4.0, 50.0);
        let hit = terrain.raycast(&Ray { origin, dir: DVec3::X * 3.0 }, 1000.0).unwrap();
        assert_eq!((hit.cell, hit.face), (wall, Axis::NX));
        assert!((hit.distance - 90.0).abs() < 1e-9);
        // A ray that starts in a block hits that block.
        let inside = Ray { origin: DVec3::new(5.0, 20.0, 5.0), dir: DVec3::X };
        assert_eq!(terrain.raycast(&inside, 10.0).unwrap().distance, 0.0);
    }

    #[test]
    fn wld_06_and_wld_08_give_studs_on_top_and_sockets_below() {
        let mut terrain = FlatTerrain::new(0);
        let ground = (FlatTerrain::GROUND * PLATE) as f64;
        let area =
            Aabb::new(DVec3::new(0.0, ground - 1.0, 0.0), DVec3::new(40.0, ground + 1.0, 40.0));
        let mut found = Vec::new();
        terrain.connectors(&area, &mut found);
        assert_eq!(found.len(), 4);
        assert!(found.iter().all(|c| c.kind == ConnectorKind::Stud && c.dir == Axis::PY));
        assert!(found.iter().any(|c| c.pos == IVec3::new(10, FlatTerrain::GROUND * PLATE, 30)));

        // A tile has no stud (SNP-02). A block in the air has a socket below.
        let tile = BlockValue::new(ColorId::GRAY, true);
        let air = IVec3::new(1, TOP + 3, 1);
        let edits = [
            BlockEdit { cell: IVec3::new(0, TOP, 0), value: tile },
            BlockEdit { cell: air, value: block(ColorId::RED) },
        ];
        terrain.set_blocks(&edits, TerrainChangeReason::Place);
        let tall = Aabb::new(area.min, area.max + DVec3::Y * 100.0);
        found.clear();
        terrain.connectors(&tall, &mut found);
        assert_eq!(found.iter().filter(|c| c.kind == ConnectorKind::Stud).count(), 4);
        let sockets: Vec<_> = found.iter().filter(|c| c.kind == ConnectorKind::Socket).collect();
        assert_eq!(sockets.len(), 1);
        assert_eq!(sockets[0].pos, air * CELL_SIZE + IVec3::new(STUD / 2, 0, STUD / 2));
    }

    #[test]
    fn a_box_hits_terrain_only_when_it_goes_into_a_block() {
        let terrain = FlatTerrain::new(0);
        let ground = (FlatTerrain::GROUND * PLATE) as f64;
        let on = Aabb::new(DVec3::new(0.0, ground, 0.0), DVec3::new(40.0, ground + 24.0, 20.0));
        assert!(!terrain.box_hits_terrain(&on));
        assert!(terrain.box_hits_terrain(&on.translated(DVec3::NEG_Y)));
    }

    #[test]
    fn gives_meshes_for_the_chunks_around_the_camera() {
        let mut terrain = FlatTerrain::new(0);
        let (mut world, pack) = (World::new(), BrickPack::default());
        terrain.update(DVec3::ZERO, 1, &mut world, &pack);
        let meshes = terrain.take_chunk_meshes();
        assert_eq!((meshes.len(), terrain.chunk_count()), (9, 9));
        let mesh = meshes[0].mesh.as_ref().unwrap();
        assert_eq!((mesh.positions.len(), mesh.indices.len()), (12, 6));
        assert_eq!(mesh.colors.len(), 4);
        assert!(terrain.take_chunk_meshes().is_empty());

        // A change makes the mesh of its chunk again.
        let cell = IVec3::new(3, TOP + 1, 3);
        terrain.set_blocks(
            &[BlockEdit { cell, value: block(ColorId::RED) }],
            TerrainChangeReason::Place,
        );
        terrain.update(DVec3::ZERO, 1, &mut world, &pack);
        let meshes = terrain.take_chunk_meshes();
        assert_eq!(meshes.len(), 1);
        assert_eq!(meshes[0].chunk, ChunkPos { x: 0, z: 0 });
        let quads = meshes[0].mesh.as_ref().unwrap().indices.len() / 6;
        assert_eq!(quads, (CHUNK_STUDS * CHUNK_STUDS) as usize + 6);

        // Chunks that the camera leaves lose their mesh.
        let far = DVec3::new((CHUNK_STUDS * STUD * 10) as f64, 0.0, 0.0);
        terrain.update(far, 1, &mut world, &pack);
        let meshes = terrain.take_chunk_meshes();
        assert_eq!(meshes.iter().filter(|update| update.mesh.is_none()).count(), 9);
        assert_eq!(meshes.len(), 18);
    }
}
