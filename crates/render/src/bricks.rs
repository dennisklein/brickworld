//! The list of bricks that the renderer draws, and the groups of equal bricks.
//!
//! The list follows the events of the world, so a frame without changes costs little.
//! In each frame, the renderer selects the visible bricks and puts them into groups
//! with the same shape. One draw call draws one group.

use brick_core::colors::ColorId;
use brick_core::glam::{DQuat, DVec3, Quat, Vec2, Vec3, Vec3Swizzles};
use brick_core::math::Aabb;
use brick_core::pack::BrickPack;
use brick_core::rot::Rot;
use brick_core::state::Place;
use brick_core::world::{Brick, BrickId, EventCursor, Frame, ObjectId, World, WorldEvent};
use bytemuck::{Pod, Zeroable};
use std::collections::HashMap;

/// What the graphics card needs for one brick.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct BrickInstance {
    /// The brick origin relative to the camera.
    pub position: [f32; 3],
    /// The direction as a quaternion. 32767 is 1.
    pub turn: [i16; 4],
    /// The color index.
    pub color: u32,
}

impl BrickInstance {
    pub fn new(position: Vec3, turn: Quat, color: ColorId) -> Self {
        let turn = turn.to_array().map(|v| (v * 32767.0).round() as i16);
        Self { position: position.to_array(), turn, color: color.index().into() }
    }
}

/// The facts of a brick shape that the drawing needs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PartInfo {
    /// The center of the bounds in brick space.
    pub center: Vec3,
    /// The distance from `center` to the corners of the bounds.
    pub radius: f32,
    /// The box around the body, without studs.
    pub body: (Vec3, Vec3),
    /// The box around the full shape.
    pub bounds: (Vec3, Vec3),
    /// COL-07: the shape has a print or a molded color, also when the body is glass.
    pub has_fixed_colors: bool,
}

/// Reads the facts of all bricks of a pack.
pub fn part_infos(pack: &BrickPack) -> Vec<PartInfo> {
    let info = |def: &brick_core::pack::BrickDef| {
        let corners = |b: &Aabb| [b.min, b.max];
        let body = Aabb::of_points(def.collision.iter().flat_map(corners)).unwrap_or(def.bounds);
        let (min, max) = (def.bounds.min.as_vec3(), def.bounds.max.as_vec3());
        PartInfo {
            center: (min + max) / 2.0,
            radius: min.distance(max) / 2.0,
            body: (body.min.as_vec3(), body.max.as_vec3()),
            bounds: (min, max),
            has_fixed_colors: def.lods[0].tints.chunks(4).any(|tint| tint[3] != 0),
        }
    };
    pack.bricks().iter().map(info).collect()
}

/// A visible brick, before it goes into a group.
#[derive(Clone, Copy, Debug)]
pub struct VisibleBrick {
    /// The number of the shape in the pack.
    pub part: usize,
    /// The origin relative to the camera.
    pub position: Vec3,
    /// The center of the bounds relative to the camera.
    pub center: Vec3,
    /// The radius around `center`.
    pub radius: f32,
    /// The direction.
    pub turn: Quat,
    /// The color.
    pub color: ColorId,
}

/// Where a frame is, relative to the camera.
#[derive(Clone, Copy)]
struct FramePose {
    pos: DVec3,
    quat: DQuat,
}

/// The bricks of the store, in one flat list.
#[derive(Default)]
pub struct BrickList {
    bricks: Vec<Brick>,
    places: HashMap<BrickId, usize>,
    cursor: EventCursor,
}

impl BrickList {
    /// Reads the changes of the world. True if a brick or an object changed.
    pub fn sync(&mut self, world: &World) -> bool {
        let Some(events) = world.events_since(&mut self.cursor) else {
            self.bricks = world.bricks().copied().collect();
            self.places = self.bricks.iter().enumerate().map(|(i, b)| (b.id, i)).collect();
            return true;
        };
        for event in events {
            match event {
                WorldEvent::BrickAdded(brick) | WorldEvent::BrickPainted { brick, .. } => {
                    self.put(*brick);
                }
                WorldEvent::BrickRemoved { brick, .. } => self.remove(brick.id),
                WorldEvent::ObjectSpawned { bricks, .. } => {
                    bricks.iter().for_each(|brick| self.put(*brick));
                }
                WorldEvent::ObjectMoved(_)
                | WorldEvent::ObjectRemoved(_)
                | WorldEvent::StudioFrontChanged(_) => {}
            }
        }
        !events.is_empty()
    }

    fn put(&mut self, brick: Brick) {
        if let Some(&place) = self.places.get(&brick.id) {
            self.bricks[place] = brick;
        } else {
            self.places.insert(brick.id, self.bricks.len());
            self.bricks.push(brick);
        }
    }

    fn remove(&mut self, id: BrickId) {
        if let Some(place) = self.places.remove(&id) {
            self.bricks.swap_remove(place);
            if let Some(moved) = self.bricks.get(place) {
                self.places.insert(moved.id, place);
            }
        }
    }

    /// Writes the bricks that this place has into `out`, relative to the camera
    /// (OBJ-02: the studio shows only its own build). Bricks that are more than
    /// `reach` away from the camera along the ground stay out (G-16).
    pub fn collect(
        &self,
        world: &World,
        infos: &[PartInfo],
        place: Place,
        camera: DVec3,
        reach: f32,
        out: &mut Vec<VisibleBrick>,
    ) {
        out.clear();
        let in_studio = place == Place::Studio;
        let still = FramePose { pos: -camera, quat: DQuat::IDENTITY };
        let objects: HashMap<ObjectId, FramePose> = world
            .objects()
            .map(|o| (o.id, FramePose { pos: o.pos - camera, quat: o.quat }))
            .collect();
        for brick in &self.bricks {
            let pose = match brick.frame {
                Frame::Studio if in_studio => &still,
                Frame::World if !in_studio => &still,
                Frame::Object(id) if !in_studio => match objects.get(&id) {
                    Some(pose) => pose,
                    None => continue,
                },
                _ => continue,
            };
            let part = brick.part.0 as usize;
            let Some(info) = infos.get(part) else { continue };
            let (position, turn) = place_brick(pose, brick.pos.as_dvec3(), brick.rot);
            let center = position + turn * info.center;
            if center.x.hypot(center.z) - info.radius < reach {
                let (radius, color) = (info.radius, brick.color);
                out.push(VisibleBrick { part, position, center, radius, turn, color });
            }
        }
    }
}

fn place_brick(frame: &FramePose, pos: DVec3, rot: Rot) -> (Vec3, Quat) {
    if frame.quat == DQuat::IDENTITY {
        return ((frame.pos + pos).as_vec3(), rot.quat().as_quat());
    }
    ((frame.pos + frame.quat * pos).as_vec3(), (frame.quat * rot.quat()).as_quat())
}

/// G-04: the box around the studio build on the floor, as the smallest and the largest
/// x and z. `None` for an empty studio.
pub fn studio_area(world: &World, infos: &[PartInfo]) -> Option<(Vec2, Vec2)> {
    let boxes = world.bricks_in(Frame::Studio).filter_map(|brick| {
        let (min, max) = infos.get(brick.part.0 as usize)?.bounds;
        let turn = |p: Vec3| (brick.pos.as_dvec3() + brick.rot.apply_f64(p.as_dvec3())).as_vec3();
        let (a, b) = (turn(min).xz(), turn(max).xz());
        Some((a.min(b), a.max(b)))
    });
    boxes.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
}

/// The position relative to the camera and the direction of a brick pose, for the ghost.
pub fn pose_from_camera(
    world: &World,
    frame: Frame,
    pos: DVec3,
    rot: Rot,
    camera: DVec3,
) -> (Vec3, Quat) {
    let pose = match frame {
        Frame::Object(id) => {
            world.object(id).map(|o| FramePose { pos: o.pos - camera, quat: o.quat })
        }
        Frame::World | Frame::Studio => None,
    };
    let still = FramePose { pos: -camera, quat: DQuat::IDENTITY };
    place_brick(&pose.unwrap_or(still), pos, rot)
}

/// The key of a group: bricks with the same shape and the same way to draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GroupKey {
    /// The number of the shape in the pack.
    pub part: usize,
    /// 0 is the full shape, 1 is the simple one.
    pub lod: usize,
    /// COL-02: the body is transparent.
    pub glass: bool,
}

/// Groups of equal bricks. The memory stays for the next frame.
#[derive(Default)]
pub struct Groups {
    slots: Vec<Vec<BrickInstance>>,
}

impl Groups {
    fn slot(key: GroupKey) -> usize {
        key.part * 4 + key.lod * 2 + usize::from(key.glass)
    }

    /// Removes all bricks.
    pub fn clear(&mut self) {
        self.slots.iter_mut().for_each(Vec::clear);
    }

    /// Adds a brick with one of its two shapes.
    pub fn add(&mut self, brick: &VisibleBrick, lod: usize) {
        let key = GroupKey { part: brick.part, lod, glass: brick.color.is_transparent() };
        let slot = Self::slot(key);
        if self.slots.len() <= slot {
            self.slots.resize_with(slot + 1, Vec::new);
        }
        self.slots[slot].push(BrickInstance::new(brick.position, brick.turn, brick.color));
    }

    /// Writes all bricks into `out` and gives each group with its range in `out`.
    pub fn pack(&self, out: &mut Vec<BrickInstance>) -> Vec<(GroupKey, std::ops::Range<usize>)> {
        let full = self.slots.iter().enumerate().filter(|(_, bricks)| !bricks.is_empty());
        full.map(|(slot, bricks)| {
            let start = out.len();
            out.extend_from_slice(bricks);
            let key = GroupKey { part: slot / 4, lod: slot / 2 % 2, glass: slot % 2 == 1 };
            (key, start..out.len())
        })
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use brick_core::glam::IVec3;
    use brick_core::pack::PartIndex;
    use brick_core::world::BrickInit;
    use brick_fixtures::fixture_pack;

    fn init(part: PartIndex, x: i32, frame: Frame) -> BrickInit {
        let pos = IVec3::new(x, 24, 0);
        BrickInit { part, color: ColorId::RED, pos, rot: Rot::IDENTITY, frame }
    }

    fn shown(list: &BrickList, world: &World, pack: &BrickPack, place: Place) -> Vec<VisibleBrick> {
        let mut out = Vec::new();
        list.collect(world, &part_infos(pack), place, DVec3::ZERO, 5000.0, &mut out);
        out
    }

    #[test]
    fn the_list_follows_the_events_of_the_world() {
        let (pack, mut world, mut list) = (fixture_pack(), World::new(), BrickList::default());
        let part = pack.find("fixture:brick-2x4").unwrap();
        let count = |list: &BrickList, world: &World| shown(list, world, &pack, Place::World).len();
        let bricks: Vec<_> =
            (0..5).map(|i| world.add_brick(init(part, i * 80, Frame::World)).unwrap()).collect();
        assert!(list.sync(&world));
        assert_eq!(count(&list, &world), 5);
        assert!(!list.sync(&world));

        world.remove_brick(bricks[1].id).unwrap();
        world.paint_brick(bricks[4].id, ColorId::GRAY).unwrap();
        world.add_brick(init(part, 900, Frame::World)).unwrap();
        world.add_brick(init(part, 90_000, Frame::World)).unwrap();
        assert!(list.sync(&world));
        let now = shown(&list, &world, &pack, Place::World);
        assert_eq!(now.len(), 5, "the brick behind the edge of the world does not show");
        assert_eq!(now.iter().filter(|b| b.color == ColorId::GRAY).count(), 1);
        for (i, brick) in list.bricks.iter().enumerate() {
            assert_eq!(list.places[&brick.id], i);
        }
    }

    #[test]
    fn obj_02_the_studio_shows_only_its_build_and_a_spawned_object_is_in_the_world() {
        let (pack, mut world, mut list) = (fixture_pack(), World::new(), BrickList::default());
        let part = pack.find("fixture:plate-2x2").unwrap();
        world.add_brick(init(part, 0, Frame::World)).unwrap();
        world.add_brick(init(part, 100, Frame::Studio)).unwrap();
        list.sync(&world);
        let studio = shown(&list, &world, &pack, Place::Studio);
        assert_eq!((studio.len(), studio[0].position.x), (1, 100.0));

        // A quarter turn about +Y moves +X to -Z.
        let quat = DQuat::from_rotation_y(std::f64::consts::FRAC_PI_2);
        world.spawn_studio(DVec3::new(0.0, 500.0, 0.0), quat).unwrap();
        list.sync(&world);
        assert!(shown(&list, &world, &pack, Place::Studio).is_empty());
        let in_world = shown(&list, &world, &pack, Place::World);
        assert_eq!(in_world.len(), 2);
        let object = in_world.iter().find(|b| b.position.y > 400.0).unwrap();
        assert!(object.position.distance(Vec3::new(0.0, 524.0, -100.0)) < 1e-3);
        assert!((object.turn * Vec3::X).distance(Vec3::NEG_Z) < 1e-5);
    }

    #[test]
    fn g_04_the_arrow_knows_how_large_the_studio_build_is() {
        let (pack, mut world) = (fixture_pack(), World::new());
        let infos = part_infos(&pack);
        assert_eq!(studio_area(&world, &infos), None);
        let part = pack.find("fixture:brick-2x4").unwrap();
        world.add_brick(init(part, 100, Frame::Studio)).unwrap();
        let turned = BrickInit { rot: Rot::new(1).unwrap(), ..init(part, 0, Frame::Studio) };
        world.add_brick(turned).unwrap();
        world.add_brick(init(part, 9000, Frame::World)).unwrap();
        let (min, max) = studio_area(&world, &infos).unwrap();
        assert_eq!((min, max), (Vec2::new(-20.0, -40.0), Vec2::new(140.0, 40.0)));
    }

    #[test]
    fn g_22_equal_bricks_are_in_one_group() {
        let (pack, mut world, mut list) = (fixture_pack(), World::new(), BrickList::default());
        let (a, b) = (PartIndex(1), PartIndex(3));
        for i in 0..60 {
            let color = if i % 10 == 0 { ColorId::TRANS_NEON_ORANGE } else { ColorId::RED };
            let part = if i % 3 == 0 { a } else { b };
            world.add_brick(BrickInit { color, ..init(part, i * 20, Frame::World) }).unwrap();
        }
        list.sync(&world);
        let (mut groups, mut data) = (Groups::default(), Vec::new());
        for brick in shown(&list, &world, &pack, Place::World) {
            groups.add(&brick, 0);
        }
        let ranges = groups.pack(&mut data);
        assert_eq!((ranges.len(), data.len()), (4, 60));
        for (key, range) in &ranges {
            let glass = u32::from(ColorId::TRANS_NEON_ORANGE.index());
            assert!(data[range.clone()].iter().all(|brick| (brick.color == glass) == key.glass));
        }
        groups.clear();
        assert!(groups.pack(&mut Vec::new()).is_empty());
    }

    #[test]
    fn the_body_box_has_no_studs() {
        let pack = fixture_pack();
        let info = part_infos(&pack)[pack.find("fixture:brick-2x4").unwrap().0 as usize];
        assert_eq!(info.body.1, Vec3::new(40.0, 0.0, 20.0));
        assert_eq!(info.bounds.1.y, 4.0);
        assert!(!info.has_fixed_colors);
    }
}
