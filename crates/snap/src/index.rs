//! The index of the bricks of one frame: where each brick is, and which connectors
//! exist at which position.
//!
//! A frame is the world, the studio build or one object. All positions here are in
//! the space of that frame, so the index of an object does not change when the object
//! flies.

use crate::hash::FastMap;
use crate::shape::{Conn, inset, ray_box, ray_span, ray_stud, rotate_box};
use brick_core::glam::{DVec3, IVec3};
use brick_core::math::{Aabb, Ray};
use brick_core::pack::{BrickDef, BrickPack, ConnectorKind, PartIndex};
use brick_core::rot::{Axis, Rot};
use brick_core::units::STUD;
use brick_core::world::{Brick, BrickId};

/// The size of a cell of the grid that finds bricks near a place: 4 studs.
const CELL: f64 = (4 * STUD) as f64;

/// One brick in the index.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Entry {
    pub id: BrickId,
    pub part: PartIndex,
    pub pos: IVec3,
    pub rot: Rot,
    /// The box around the full shape with studs, in the frame.
    pub bounds: Aabb,
}

impl Entry {
    /// The collision boxes of the brick in the frame, in true size.
    pub fn boxes<'a>(&self, def: &'a BrickDef) -> impl Iterator<Item = Aabb> + use<'a> {
        let (pos, rot) = (self.pos.as_dvec3(), self.rot);
        def.collision.iter().map(move |b| rotate_box(rot, b).translated(pos))
    }

    /// The connectors of the brick in the frame.
    pub fn conns<'a>(&self, def: &'a BrickDef) -> impl Iterator<Item = Conn> + use<'a> {
        let (pos, rot) = (self.pos, self.rot);
        def.connectors.iter().map(move |c| Conn::placed(c, pos, rot))
    }
}

/// What a ray hit in one frame.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RayHit {
    pub id: BrickId,
    /// Distance from the ray origin.
    pub t: f64,
    /// The direction out of the surface.
    pub normal: DVec3,
    /// The base and the direction of the stud, if the ray hit a stud.
    pub stud: Option<(IVec3, Axis)>,
}

/// The bricks of one frame.
#[derive(Default)]
pub(crate) struct FrameIndex {
    slots: Vec<Option<Entry>>,
    free: Vec<u32>,
    ids: FastMap<BrickId, u32>,
    /// The slots of the bricks whose bounds are in a cell.
    grid: FastMap<IVec3, Vec<u32>>,
    /// The number of connectors at a position with a kind and a direction.
    conns: FastMap<Conn, u16>,
    /// A box around all bricks. It grows with each brick and starts again when the
    /// frame is empty.
    extent: Option<Aabb>,
}

fn cells(b: &Aabb) -> impl Iterator<Item = IVec3> + use<> {
    let (min, max) = ((b.min / CELL).floor().as_ivec3(), (b.max / CELL).floor().as_ivec3());
    (min.x..=max.x).flat_map(move |x| {
        (min.y..=max.y).flat_map(move |y| (min.z..=max.z).map(move |z| IVec3::new(x, y, z)))
    })
}

impl FrameIndex {
    /// The number of bricks.
    pub fn len(&self) -> usize {
        self.ids.len()
    }

    /// A box that contains all bricks. `None` for an empty frame.
    pub fn extent(&self) -> Option<Aabb> {
        self.extent
    }

    /// Adds a brick. A brick with a part that the pack does not have is ignored.
    pub fn insert(&mut self, pack: &BrickPack, brick: &Brick) {
        let Some(def) = pack.get(brick.part) else { return };
        self.remove(pack, brick.id);
        let bounds = rotate_box(brick.rot, &def.bounds).translated(brick.pos.as_dvec3());
        let entry =
            Entry { id: brick.id, part: brick.part, pos: brick.pos, rot: brick.rot, bounds };
        let slot = match self.free.pop() {
            Some(slot) => {
                self.slots[slot as usize] = Some(entry);
                slot
            }
            None => {
                self.slots.push(Some(entry));
                (self.slots.len() - 1) as u32
            }
        };
        self.ids.insert(brick.id, slot);
        for cell in cells(&bounds) {
            self.grid.entry(cell).or_default().push(slot);
        }
        for conn in entry.conns(def) {
            *self.conns.entry(conn).or_default() += 1;
        }
        self.extent = Some(
            self.extent.map_or(bounds, |e| Aabb::new(e.min.min(bounds.min), e.max.max(bounds.max))),
        );
    }

    /// Removes a brick. It does nothing for a brick that is not in the index.
    pub fn remove(&mut self, pack: &BrickPack, id: BrickId) {
        let Some(slot) = self.ids.remove(&id) else { return };
        let Some(entry) = self.slots[slot as usize].take() else { return };
        self.free.push(slot);
        for cell in cells(&entry.bounds) {
            if let Some(list) = self.grid.get_mut(&cell) {
                list.retain(|other| *other != slot);
                if list.is_empty() {
                    self.grid.remove(&cell);
                }
            }
        }
        if let Some(def) = pack.get(entry.part) {
            for conn in entry.conns(def) {
                if let Some(count) = self.conns.get_mut(&conn) {
                    *count -= 1;
                    if *count == 0 {
                        self.conns.remove(&conn);
                    }
                }
            }
        }
        if self.ids.is_empty() {
            self.extent = None;
        }
    }

    /// True when a brick has this connector at this position.
    pub fn has(&self, kind: ConnectorKind, pos: IVec3, dir: Axis) -> bool {
        self.conns.contains_key(&Conn { kind, pos, dir })
    }

    /// The bricks whose bounds overlap the box. `scratch` keeps its memory between
    /// calls.
    pub fn query<'a>(
        &'a self,
        b: &Aabb,
        scratch: &'a mut Vec<u32>,
    ) -> impl Iterator<Item = &'a Entry> + use<'a> {
        scratch.clear();
        if self.extent.is_some_and(|extent| extent.overlaps(b)) {
            for cell in cells(b) {
                if let Some(list) = self.grid.get(&cell) {
                    scratch.extend_from_slice(list);
                }
            }
            scratch.sort_unstable();
            scratch.dedup();
        }
        let b = *b;
        scratch
            .iter()
            .filter_map(|slot| self.slots[*slot as usize].as_ref())
            .filter(move |entry| entry.bounds.overlaps(&b))
    }

    /// True when the body of a brick overlaps the box. The bodies are a little
    /// smaller for this test, so a box that touches a brick does not overlap it.
    pub fn body_overlaps(&self, pack: &BrickPack, b: &Aabb, scratch: &mut Vec<u32>) -> bool {
        self.query(b, scratch).any(|entry| {
            pack.get(entry.part)
                .is_some_and(|def| entry.boxes(def).any(|body| inset(&body).overlaps(b)))
        })
    }

    /// The first brick that the ray hits within `max` LDU: its body or one of its studs.
    pub fn raycast(&self, pack: &BrickPack, ray: &Ray, max: f64) -> Option<RayHit> {
        let extent = self.extent?;
        if !ray.origin.is_finite() || !ray.dir.is_finite() || ray.dir.length_squared() < 1e-12 {
            return None;
        }
        let (start, end) = ray_span(ray, &extent)?;
        let end = end.min(max);
        if start > end {
            return None;
        }
        // Walk through the cells of the grid along the ray.
        let from = ray.at(start);
        let mut cell = (from / CELL).floor().as_ivec3();
        let step = ray.dir.signum().as_ivec3();
        let (mut next, mut delta) = (DVec3::INFINITY, DVec3::INFINITY);
        for i in 0..3 {
            if ray.dir[i].abs() > 1e-12 {
                let border = f64::from(cell[i] + i32::from(ray.dir[i] > 0.0)) * CELL;
                next[i] = start + (border - from[i]) / ray.dir[i];
                delta[i] = CELL / ray.dir[i].abs();
            }
        }
        let mut best: Option<RayHit> = None;
        loop {
            for slot in self.grid.get(&cell).into_iter().flatten() {
                let Some(entry) = &self.slots[*slot as usize] else { continue };
                let limit = best.map_or(max, |hit| hit.t);
                if let Some(hit) = hit_entry(pack, entry, ray, limit) {
                    best = Some(hit);
                }
            }
            let axis = if next.x <= next.y && next.x <= next.z {
                0
            } else if next.y <= next.z {
                1
            } else {
                2
            };
            // A hit in this cell is the first one: later cells are farther away.
            if best.is_some_and(|hit| hit.t <= next[axis]) || next[axis] >= end {
                return best;
            }
            cell[axis] += step[axis];
            next[axis] += delta[axis];
        }
    }
}

/// The nearest hit of the ray on one brick, if it is nearer than `limit`.
fn hit_entry(pack: &BrickPack, entry: &Entry, ray: &Ray, limit: f64) -> Option<RayHit> {
    let (near, _) = ray_span(ray, &entry.bounds)?;
    if near >= limit {
        return None;
    }
    let def = pack.get(entry.part)?;
    let mut best: Option<RayHit> = None;
    let mut keep = |t: f64, normal: DVec3, stud: Option<(IVec3, Axis)>| {
        if t < best.map_or(limit, |hit| hit.t) {
            best = Some(RayHit { id: entry.id, t, normal, stud });
        }
    };
    for body in entry.boxes(def) {
        if let Some((t, side)) = ray_box(ray, &body) {
            keep(t, side.vector().as_dvec3(), None);
        }
    }
    for conn in entry.conns(def).filter(|conn| conn.kind == ConnectorKind::Stud) {
        if let Some((t, normal)) = ray_stud(ray, conn.pos, conn.dir) {
            keep(t, normal, Some((conn.pos, conn.dir)));
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use brick_core::colors::ColorId;
    use brick_core::units::BRICK;
    use brick_core::world::Frame;
    use brick_fixtures::fixture_pack;

    fn brick(pack: &BrickPack, id: u32, part: &str, pos: [i32; 3]) -> Brick {
        Brick {
            id: BrickId(id),
            part: pack.find(part).unwrap(),
            color: ColorId::RED,
            pos: IVec3::from(pos),
            rot: Rot::IDENTITY,
            frame: Frame::World,
            scenery: None,
        }
    }

    #[test]
    fn keeps_the_connectors_of_added_bricks_and_drops_them_with_the_brick() {
        let pack = fixture_pack();
        let mut index = FrameIndex::default();
        index.insert(&pack, &brick(&pack, 1, "fixture:brick-1x1", [0, BRICK, 0]));
        index.insert(&pack, &brick(&pack, 2, "fixture:brick-1x1", [0, 2 * BRICK, 0]));
        assert_eq!(index.len(), 2);
        // The stud of the lower brick and the socket of the upper brick are together.
        let at = IVec3::new(0, BRICK, 0);
        assert!(index.has(ConnectorKind::Stud, at, Axis::PY));
        assert!(index.has(ConnectorKind::Socket, at, Axis::NY));
        assert!(!index.has(ConnectorKind::Stud, at, Axis::NY));
        index.remove(&pack, BrickId(1));
        assert!(!index.has(ConnectorKind::Stud, at, Axis::PY));
        assert!(index.has(ConnectorKind::Socket, at, Axis::NY));
        index.remove(&pack, BrickId(2));
        index.remove(&pack, BrickId(2));
        assert_eq!(index.len(), 0);
        assert!(index.extent().is_none() && index.grid.is_empty() && index.conns.is_empty());
    }

    #[test]
    fn finds_the_bricks_in_a_box_one_time_each() {
        let pack = fixture_pack();
        let mut index = FrameIndex::default();
        // This brick is in more than one cell of the grid.
        index.insert(&pack, &brick(&pack, 1, "fixture:brick-2x4", [80, BRICK, 80]));
        index.insert(&pack, &brick(&pack, 2, "fixture:brick-1x1", [400, BRICK, 0]));
        let mut scratch = Vec::new();
        let all = Aabb::new(DVec3::splat(-500.0), DVec3::splat(500.0));
        let ids: Vec<u32> = index.query(&all, &mut scratch).map(|e| e.id.0).collect();
        assert_eq!(ids, [1, 2]);
        let near = Aabb::new(DVec3::new(100.0, 0.0, 70.0), DVec3::new(130.0, 10.0, 90.0));
        assert_eq!(index.query(&near, &mut scratch).count(), 1);
        assert!(index.body_overlaps(&pack, &near, &mut scratch));
        // A box that only touches the side of the brick.
        let next = Aabb::new(DVec3::new(120.0, 0.0, 70.0), DVec3::new(140.0, 10.0, 90.0));
        assert!(!index.body_overlaps(&pack, &next, &mut scratch));
    }

    #[test]
    fn a_ray_finds_the_first_brick_also_far_away() {
        let pack = fixture_pack();
        let mut index = FrameIndex::default();
        for i in 0..20 {
            index.insert(
                &pack,
                &brick(&pack, i + 1, "fixture:brick-1x1", [0, BRICK, i as i32 * 100]),
            );
        }
        let ray = Ray { origin: DVec3::new(0.0, 12.0, 2500.0), dir: DVec3::NEG_Z };
        let hit = index.raycast(&pack, &ray, 3000.0).unwrap();
        assert_eq!(hit.id, BrickId(20));
        assert_eq!((hit.t, hit.normal, hit.stud), (590.0, DVec3::Z, None));
        assert!(index.raycast(&pack, &ray, 500.0).is_none());
        // Down on the stud of the first brick.
        let down = Ray { origin: DVec3::new(2.0, 100.0, 1.0), dir: DVec3::NEG_Y };
        let hit = index.raycast(&pack, &down, 3000.0).unwrap();
        assert_eq!((hit.id, hit.t), (BrickId(1), 100.0 - 28.0));
        assert_eq!(hit.stud, Some((IVec3::new(0, BRICK, 0), Axis::PY)));
        // Past all bricks.
        let past = Ray { origin: DVec3::new(15.0, 12.0, 2500.0), dir: DVec3::NEG_Z };
        assert!(index.raycast(&pack, &past, 3000.0).is_none());
    }
}
