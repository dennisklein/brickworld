//! The brick and object model, and the store that holds it.
//!
//! BRICK. One piece from the catalog (also a plate, a slope or a tree) with a part,
//! a color and a pose. The pose is an integer position in LDU and a [`Rot`].
//!
//! FRAME. The space in which a brick has its pose ([`Frame`]): the world, the build
//! in the studio (OBJ-02), or one object. Poses are exact in each frame. Only the pose
//! of an object has fractions, so an object can fly at any angle (C-03) and its bricks
//! stay exactly connected.
//!
//! OBJECT. A group of bricks that moves as one unit (OBJ-01). Only a spawn from the
//! studio makes one (NON-08). Bricks can join it later (C-03).
//!
//! SCENERY. Generated bricks such as trees (WLD-04). They are usual bricks (G-20) with
//! a [`SceneryKey`]. The terrain module adds them when it loads a chunk and unloads
//! them with the chunk. The store keeps which ones the player deleted or painted
//! (WLD-05).
//!
//! TERRAIN is not in this store. See [`crate::terrain`].
//!
//! CHANGES. The store is the single owner of this data. All modules change it only
//! through its methods. Each change adds a [`WorldEvent`] to a log. A module that
//! keeps its own data about bricks (the renderer, the snap engine) owns an
//! [`EventCursor`] and reads the new events with [`World::events_since`], at least
//! one time in each frame. The game loop empties the log at the end of the frame.

use crate::colors::ColorId;
use crate::pack::PartIndex;
use crate::rot::Rot;
use glam::{DQuat, DVec3, IVec3};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;

/// Identity of a brick. It never changes and is not used again after a deletion.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BrickId(pub u32);

/// Identity of an object.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ObjectId(pub u32);

/// A key of a scenery brick that is the same each time its chunk loads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SceneryKey(pub u64);

/// The space in which a brick has its pose.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Frame {
    /// The world. Frame space is world space.
    World,
    /// The build in the studio. It is a separate space with its floor at y = 0.
    Studio,
    /// An object. [`GameObject`] gives the pose of the frame in the world.
    Object(ObjectId),
}

/// A placed brick. It is small and `Copy`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Brick {
    /// Identity.
    pub id: BrickId,
    /// Which brick of the catalog.
    pub part: PartIndex,
    /// Body color.
    pub color: ColorId,
    /// Position of the brick origin in its frame, in LDU.
    pub pos: IVec3,
    /// Direction in its frame.
    pub rot: Rot,
    /// The frame.
    pub frame: Frame,
    /// Only for scenery.
    pub scenery: Option<SceneryKey>,
}

/// The data of a new brick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BrickInit {
    /// Which brick of the catalog.
    pub part: PartIndex,
    /// Body color.
    pub color: ColorId,
    /// Position in the frame.
    pub pos: IVec3,
    /// Direction in the frame.
    pub rot: Rot,
    /// The frame.
    pub frame: Frame,
}

/// A group of bricks that moves as one unit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GameObject {
    /// Identity.
    pub id: ObjectId,
    /// Pose of the object frame in the world: world = pos + quat * local.
    pub pos: DVec3,
    /// See `pos`.
    pub quat: DQuat,
    /// G-04: the nose of the object. It points along the local -Z axis, turned by this
    /// number of quarter turns (0 to 3) about the local +Y axis.
    pub front: u8,
}

impl GameObject {
    /// A point of the object frame in world space.
    pub fn to_world(&self, local: DVec3) -> DVec3 {
        self.pos + self.quat * local
    }

    /// G-04: the direction of the nose in world space.
    pub fn nose(&self) -> DVec3 {
        self.quat
            * DQuat::from_rotation_y(self.front as f64 * std::f64::consts::FRAC_PI_2)
            * DVec3::NEG_Z
    }
}

/// Why a brick went away. Only `Delete` is an action of the player on one brick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoveReason {
    /// The player deleted this brick (PRT-07, OBJ-11).
    Delete,
    /// The chunk of a scenery brick went out of memory.
    Unload,
    /// The player removed the full object (G-26).
    Object,
    /// The player emptied the studio (G-09).
    Discard,
}

/// One change of the store.
#[derive(Clone, Debug, PartialEq)]
pub enum WorldEvent {
    /// A new brick.
    BrickAdded(Brick),
    /// A brick went away.
    BrickRemoved {
        /// The brick as it was.
        brick: Brick,
        /// Why.
        reason: RemoveReason,
    },
    /// A brick has a new color.
    BrickPainted {
        /// The brick with its new color.
        brick: Brick,
        /// The color before.
        previous: ColorId,
    },
    /// OBJ-09: the studio build became this object. The bricks have a new frame.
    ObjectSpawned {
        /// The new object.
        object: GameObject,
        /// Its bricks, with their new frame.
        bricks: Vec<Brick>,
    },
    /// An object has a new pose.
    ObjectMoved(GameObject),
    /// An object went away. It comes after the `BrickRemoved` events of its bricks.
    ObjectRemoved(GameObject),
    /// G-04: the arrow that shows the front of the studio build turned.
    StudioFrontChanged(u8),
}

/// The position of a reader in the event log. A new cursor has seen nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EventCursor {
    epoch: u64,
    next: u64,
}

/// An error of a store method. The store did not change.
#[derive(Clone, Debug, PartialEq)]
pub enum WorldError {
    /// No brick has this id.
    UnknownBrick(BrickId),
    /// No object has this id.
    UnknownObject(ObjectId),
    /// The brick is not scenery.
    NotScenery(BrickId),
    /// OBJ-09: a spawn needs at least one brick in the studio.
    EmptyStudio,
    /// A snapshot is not consistent.
    BadSnapshot(String),
}

impl fmt::Display for WorldError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownBrick(id) => write!(f, "unknown brick {}", id.0),
            Self::UnknownObject(id) => write!(f, "unknown object {}", id.0),
            Self::NotScenery(id) => write!(f, "brick {} is not scenery", id.0),
            Self::EmptyStudio => write!(f, "the studio has no bricks"),
            Self::BadSnapshot(text) => write!(f, "bad snapshot: {text}"),
        }
    }
}

impl std::error::Error for WorldError {}

/// The part of the save file that this store owns. Plain data. The save module
/// converts each [`PartIndex`] to its part id text and back.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorldSnapshot {
    /// The next free id for bricks and objects.
    pub next_id: u32,
    /// All bricks without scenery.
    pub bricks: Vec<Brick>,
    /// All objects.
    pub objects: Vec<GameObject>,
    /// G-04: the front of the studio build, 0 to 3.
    pub studio_front: u8,
    /// WLD-05: scenery that the player deleted.
    pub scenery_removed: Vec<SceneryKey>,
    /// WLD-05: scenery that the player painted.
    pub scenery_painted: Vec<(SceneryKey, ColorId)>,
}

#[derive(Default)]
struct Data {
    bricks: BTreeMap<BrickId, Brick>,
    frames: BTreeMap<Frame, BTreeSet<BrickId>>,
    objects: BTreeMap<ObjectId, GameObject>,
    scenery_ids: HashMap<SceneryKey, BrickId>,
    scenery_removed: BTreeSet<SceneryKey>,
    scenery_painted: BTreeMap<SceneryKey, ColorId>,
    next_id: u32,
    studio_front: u8,
}

impl Data {
    fn insert(&mut self, brick: Brick) {
        self.bricks.insert(brick.id, brick);
        self.frames.entry(brick.frame).or_default().insert(brick.id);
        if let Some(key) = brick.scenery {
            self.scenery_ids.insert(key, brick.id);
        }
    }

    fn drop_brick(&mut self, brick: &Brick) {
        self.bricks.remove(&brick.id);
        if let Some(set) = self.frames.get_mut(&brick.frame) {
            set.remove(&brick.id);
        }
        if let Some(key) = brick.scenery {
            self.scenery_ids.remove(&key);
        }
    }

    fn take_id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id - 1
    }
}

/// The store for bricks, objects and the studio build.
pub struct World {
    data: Data,
    events: Vec<WorldEvent>,
    /// Sequence number of `events[0]`.
    first_event: u64,
    /// Where the events of the frame in progress start in `events`. The events before
    /// it are from the frame before.
    frame_start: usize,
    /// Increases when `load` replaces all data. Old cursors are then not valid.
    epoch: u64,
    revision: u64,
}

impl Default for World {
    fn default() -> Self {
        Self::new()
    }
}

impl World {
    /// An empty store.
    pub fn new() -> Self {
        let data = Data { next_id: 1, ..Data::default() };
        Self { data, events: Vec::new(), first_event: 0, frame_start: 0, epoch: 1, revision: 0 }
    }

    // ---- Bricks ----

    /// Adds a brick of the player. The store does not examine connections or collisions.
    pub fn add_brick(&mut self, init: BrickInit) -> Result<Brick, WorldError> {
        if let Frame::Object(id) = init.frame
            && !self.data.objects.contains_key(&id)
        {
            return Err(WorldError::UnknownObject(id));
        }
        let BrickInit { part, color, pos, rot, frame } = init;
        let id = BrickId(self.data.take_id());
        let brick = Brick { id, part, color, pos, rot, frame, scenery: None };
        self.data.insert(brick);
        self.changed(WorldEvent::BrickAdded(brick));
        Ok(brick)
    }

    /// Adds a scenery brick to the world frame. It returns `None` if the player deleted
    /// this brick before or if it is there already. A painted brick keeps its paint.
    pub fn add_scenery(
        &mut self,
        key: SceneryKey,
        part: PartIndex,
        color: ColorId,
        pos: IVec3,
        rot: Rot,
    ) -> Option<Brick> {
        if self.data.scenery_removed.contains(&key) || self.data.scenery_ids.contains_key(&key) {
            return None;
        }
        let color = self.data.scenery_painted.get(&key).copied().unwrap_or(color);
        let id = BrickId(self.data.take_id());
        let brick = Brick { id, part, color, pos, rot, frame: Frame::World, scenery: Some(key) };
        self.data.insert(brick);
        self.events.push(WorldEvent::BrickAdded(brick));
        Some(brick)
    }

    /// Takes a scenery brick out of memory when its chunk unloads. It can load again.
    pub fn unload_scenery(&mut self, id: BrickId) -> Result<(), WorldError> {
        let brick = self.require(id)?;
        if brick.scenery.is_none() {
            return Err(WorldError::NotScenery(id));
        }
        self.data.drop_brick(&brick);
        self.events.push(WorldEvent::BrickRemoved { brick, reason: RemoveReason::Unload });
        Ok(())
    }

    /// Deletes one brick (PRT-07, OBJ-11). Deleted scenery does not come back (WLD-05).
    /// An object goes away with its last brick.
    pub fn remove_brick(&mut self, id: BrickId) -> Result<Brick, WorldError> {
        let brick = self.require(id)?;
        self.data.drop_brick(&brick);
        if let Some(key) = brick.scenery {
            self.data.scenery_removed.insert(key);
            self.data.scenery_painted.remove(&key);
        }
        self.changed(WorldEvent::BrickRemoved { brick, reason: RemoveReason::Delete });
        if let Frame::Object(object_id) = brick.frame
            && self.frame_len(brick.frame) == 0
            && let Some(object) = self.data.objects.remove(&object_id)
        {
            self.data.frames.remove(&brick.frame);
            self.changed(WorldEvent::ObjectRemoved(object));
        }
        Ok(brick)
    }

    /// COL-05. Painted scenery stays painted (WLD-05).
    pub fn paint_brick(&mut self, id: BrickId, color: ColorId) -> Result<Brick, WorldError> {
        let previous = self.require(id)?;
        if previous.color == color {
            return Ok(previous);
        }
        let brick = Brick { color, ..previous };
        self.data.bricks.insert(id, brick);
        if let Some(key) = brick.scenery {
            self.data.scenery_painted.insert(key, color);
        }
        self.changed(WorldEvent::BrickPainted { brick, previous: previous.color });
        Ok(brick)
    }

    /// The brick with this id.
    pub fn brick(&self, id: BrickId) -> Option<&Brick> {
        self.data.bricks.get(&id)
    }

    /// All bricks, in the order of their ids.
    pub fn bricks(&self) -> impl Iterator<Item = &Brick> {
        self.data.bricks.values()
    }

    /// The bricks of one frame, in the order of their ids.
    pub fn bricks_in(&self, frame: Frame) -> impl Iterator<Item = &Brick> {
        self.data.frames.get(&frame).into_iter().flatten().map(|id| &self.data.bricks[id])
    }

    /// The number of bricks in a frame.
    pub fn frame_len(&self, frame: Frame) -> usize {
        self.data.frames.get(&frame).map_or(0, BTreeSet::len)
    }

    /// UI-07: the number of bricks of the player.
    pub fn player_brick_count(&self) -> usize {
        self.data.bricks.len() - self.data.scenery_ids.len()
    }

    /// UI-07: the number of scenery bricks in memory.
    pub fn scenery_brick_count(&self) -> usize {
        self.data.scenery_ids.len()
    }

    // ---- Objects ----

    /// OBJ-09: makes an object from all bricks of the studio. The bricks keep their ids
    /// and their poses, which are now poses in the object frame. The studio is then
    /// empty, and its front arrow is at the start position again.
    pub fn spawn_studio(&mut self, pos: DVec3, quat: DQuat) -> Result<GameObject, WorldError> {
        let ids = self.data.frames.remove(&Frame::Studio).unwrap_or_default();
        if ids.is_empty() {
            return Err(WorldError::EmptyStudio);
        }
        let object = GameObject {
            id: ObjectId(self.data.take_id()),
            pos,
            quat,
            front: self.data.studio_front,
        };
        let frame = Frame::Object(object.id);
        let mut bricks = Vec::with_capacity(ids.len());
        for id in &ids {
            let brick = self.data.bricks.get_mut(id).expect("frame lists only known bricks");
            brick.frame = frame;
            bricks.push(*brick);
        }
        self.data.frames.insert(frame, ids);
        self.data.objects.insert(object.id, object);
        self.changed(WorldEvent::ObjectSpawned { object, bricks });
        self.set_studio_front(0);
        Ok(object)
    }

    /// Gives an object a new pose.
    pub fn move_object(
        &mut self,
        id: ObjectId,
        pos: DVec3,
        quat: DQuat,
    ) -> Result<GameObject, WorldError> {
        let object = self.data.objects.get_mut(&id).ok_or(WorldError::UnknownObject(id))?;
        object.pos = pos;
        object.quat = quat;
        let object = *object;
        self.changed(WorldEvent::ObjectMoved(object));
        Ok(object)
    }

    /// G-26: removes an object and all its bricks.
    pub fn remove_object(&mut self, id: ObjectId) -> Result<(), WorldError> {
        let object = self.data.objects.remove(&id).ok_or(WorldError::UnknownObject(id))?;
        self.remove_frame(Frame::Object(id), RemoveReason::Object);
        self.changed(WorldEvent::ObjectRemoved(object));
        Ok(())
    }

    /// The object with this id.
    pub fn object(&self, id: ObjectId) -> Option<&GameObject> {
        self.data.objects.get(&id)
    }

    /// All objects, in the order of their ids.
    pub fn objects(&self) -> impl Iterator<Item = &GameObject> {
        self.data.objects.values()
    }

    /// A point of a frame in world space. The studio has no place in the world: its
    /// points stay as they are.
    pub fn frame_to_world(&self, frame: Frame, point: DVec3) -> DVec3 {
        match frame {
            Frame::Object(id) => self.data.objects.get(&id).map_or(point, |o| o.to_world(point)),
            Frame::World | Frame::Studio => point,
        }
    }

    // ---- Studio ----

    /// G-04: the front of the studio build, 0 to 3. See [`GameObject::front`].
    pub fn studio_front(&self) -> u8 {
        self.data.studio_front
    }

    /// G-04: turns the arrow that shows the front of the build.
    pub fn set_studio_front(&mut self, front: u8) {
        let front = front % 4;
        if front != self.data.studio_front {
            self.data.studio_front = front;
            self.changed(WorldEvent::StudioFrontChanged(front));
        }
    }

    /// G-09: the Discard button empties the studio.
    pub fn discard_studio(&mut self) {
        self.remove_frame(Frame::Studio, RemoveReason::Discard);
        self.set_studio_front(0);
        self.revision += 1;
    }

    // ---- Events and save ----

    /// The events that this cursor has not seen, and moves the cursor to the end.
    /// `None` means that the reader missed events or that `load` replaced all data:
    /// the reader must build its own data again from [`World::bricks`] and
    /// [`World::objects`]. A new cursor always gets `None` the first time.
    ///
    /// The log keeps the events of the frame in progress and of the frame before. So
    /// a reader that reads one time in each frame gets each event one time, also the
    /// events that came later in the frame than its own turn, for example scenery
    /// that the terrain loads after the tools and features.
    pub fn events_since(&self, cursor: &mut EventCursor) -> Option<&[WorldEvent]> {
        let end = self.first_event + self.events.len() as u64;
        let seen = (cursor.epoch == self.epoch && cursor.next >= self.first_event)
            .then(|| (cursor.next - self.first_event) as usize);
        *cursor = EventCursor { epoch: self.epoch, next: end };
        seen.map(|from| &self.events[from.min(self.events.len())..])
    }

    /// Ends the frame for the event log: the events of the frame before go away, and
    /// the events of this frame stay for one more frame. The game loop calls it at the
    /// end of each frame.
    pub fn end_frame(&mut self) {
        self.events.drain(..self.frame_start);
        self.first_event += self.frame_start as u64;
        self.frame_start = self.events.len();
    }

    /// A number that increases with each change that the save file must keep.
    /// It does not change when scenery loads or unloads.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The data for the save file.
    pub fn snapshot(&self) -> WorldSnapshot {
        WorldSnapshot {
            next_id: self.data.next_id,
            bricks: self.bricks().filter(|b| b.scenery.is_none()).copied().collect(),
            objects: self.objects().copied().collect(),
            studio_front: self.data.studio_front,
            scenery_removed: self.data.scenery_removed.iter().copied().collect(),
            scenery_painted: self.data.scenery_painted.iter().map(|(k, c)| (*k, *c)).collect(),
        }
    }

    /// Replaces all data. Scenery in memory goes away, and the terrain module adds it
    /// again. If the snapshot is not consistent, the store does not change.
    pub fn load(&mut self, snapshot: &WorldSnapshot) -> Result<(), WorldError> {
        let bad = |text: String| Err(WorldError::BadSnapshot(text));
        let mut data = Data { studio_front: snapshot.studio_front % 4, ..Data::default() };
        let mut max_id = 0;
        for object in &snapshot.objects {
            if data.objects.insert(object.id, *object).is_some() {
                return bad(format!("object id {} is used two times", object.id.0));
            }
            max_id = max_id.max(object.id.0);
        }
        for brick in &snapshot.bricks {
            if brick.scenery.is_some() {
                return bad(format!("brick {} is scenery", brick.id.0));
            }
            if let Frame::Object(id) = brick.frame
                && !data.objects.contains_key(&id)
            {
                return bad(format!("brick {} is in the unknown object {}", brick.id.0, id.0));
            }
            if data.bricks.contains_key(&brick.id)
                || data.objects.contains_key(&ObjectId(brick.id.0))
            {
                return bad(format!("id {} is used two times", brick.id.0));
            }
            data.insert(*brick);
            max_id = max_id.max(brick.id.0);
        }
        if let Some(object) =
            data.objects.keys().find(|id| !data.frames.contains_key(&Frame::Object(**id)))
        {
            return bad(format!("object {} has no bricks", object.0));
        }
        data.scenery_removed = snapshot.scenery_removed.iter().copied().collect();
        data.scenery_painted = snapshot.scenery_painted.iter().copied().collect();
        data.next_id = snapshot.next_id.max(max_id + 1).max(1);
        self.data = data;
        self.first_event += self.events.len() as u64;
        self.events.clear();
        self.frame_start = 0;
        self.epoch += 1;
        self.revision += 1;
        Ok(())
    }

    // ---- Internal ----

    fn require(&self, id: BrickId) -> Result<Brick, WorldError> {
        self.data.bricks.get(&id).copied().ok_or(WorldError::UnknownBrick(id))
    }

    fn changed(&mut self, event: WorldEvent) {
        self.events.push(event);
        self.revision += 1;
    }

    fn remove_frame(&mut self, frame: Frame, reason: RemoveReason) {
        for id in self.data.frames.remove(&frame).unwrap_or_default() {
            if let Some(brick) = self.data.bricks.remove(&id) {
                self.events.push(WorldEvent::BrickRemoved { brick, reason });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn init(frame: Frame) -> BrickInit {
        BrickInit {
            part: PartIndex(0),
            color: ColorId::RED,
            pos: IVec3::new(0, 24, 0),
            rot: Rot::IDENTITY,
            frame,
        }
    }

    fn names(events: &[WorldEvent]) -> Vec<&'static str> {
        events
            .iter()
            .map(|event| match event {
                WorldEvent::BrickAdded(_) => "added",
                WorldEvent::BrickRemoved { .. } => "removed",
                WorldEvent::BrickPainted { .. } => "painted",
                WorldEvent::ObjectSpawned { .. } => "spawned",
                WorldEvent::ObjectMoved(_) => "moved",
                WorldEvent::ObjectRemoved(_) => "object removed",
                WorldEvent::StudioFrontChanged(_) => "front",
            })
            .collect()
    }

    #[test]
    fn adds_paints_and_deletes_bricks() {
        let mut world = World::new();
        let mut cursor = EventCursor::default();
        assert!(world.events_since(&mut cursor).is_none(), "a new reader builds from scratch");
        let brick = world.add_brick(init(Frame::World)).unwrap();
        assert_eq!(world.brick(brick.id), Some(&brick));
        assert_eq!(world.paint_brick(brick.id, ColorId::GRAY).unwrap().color, ColorId::GRAY);
        world.paint_brick(brick.id, ColorId::GRAY).unwrap();
        world.remove_brick(brick.id).unwrap();
        assert_eq!(world.brick(brick.id), None);
        assert_eq!(
            names(world.events_since(&mut cursor).unwrap()),
            ["added", "painted", "removed"]
        );
        assert_eq!(world.revision(), 3);
        assert_eq!(world.remove_brick(brick.id), Err(WorldError::UnknownBrick(brick.id)));
        assert_eq!(
            world.add_brick(init(Frame::Object(ObjectId(7)))),
            Err(WorldError::UnknownObject(ObjectId(7)))
        );
    }

    #[test]
    fn a_reader_gets_each_event_one_time_and_knows_when_it_missed_some() {
        let mut world = World::new();
        let (mut a, mut b) = (EventCursor::default(), EventCursor::default());
        world.events_since(&mut a);
        world.events_since(&mut b);
        world.add_brick(init(Frame::World)).unwrap();
        assert_eq!(world.events_since(&mut a).unwrap().len(), 1);
        assert_eq!(world.events_since(&mut a).unwrap().len(), 0);
        // An event that comes after the turn of reader a, in the same frame.
        world.add_brick(init(Frame::World)).unwrap();
        world.end_frame();
        world.add_brick(init(Frame::World)).unwrap();
        assert_eq!(world.events_since(&mut a).unwrap().len(), 2);
        // Reader b reads one frame later than the events came: it gets all of them.
        assert_eq!(world.events_since(&mut b).unwrap().len(), 3);
        world.end_frame();
        assert_eq!(world.events_since(&mut a).unwrap().len(), 0);
        // Reader b does not read for two frames: it must build its data again.
        for _ in 0..2 {
            world.add_brick(init(Frame::World)).unwrap();
            world.end_frame();
        }
        assert!(world.events_since(&mut b).is_none());
        assert_eq!(world.events_since(&mut b).unwrap().len(), 0);
    }

    #[test]
    fn obj_09_spawns_the_studio_build_as_an_object_and_keeps_the_arrangement() {
        let mut world = World::new();
        let a = world.add_brick(init(Frame::Studio)).unwrap();
        let b = world
            .add_brick(BrickInit {
                pos: IVec3::new(0, 48, 0),
                rot: Rot::new(1).unwrap(),
                ..init(Frame::Studio)
            })
            .unwrap();
        world.set_studio_front(1);
        let object = world.spawn_studio(DVec3::new(200.0, 800.0, -400.0), DQuat::IDENTITY).unwrap();
        assert_eq!(object.front, 1);
        assert!(object.nose().distance(DVec3::NEG_X) < 1e-12);
        assert_eq!((world.frame_len(Frame::Studio), world.studio_front()), (0, 0));
        let frame = Frame::Object(object.id);
        assert_eq!(world.bricks_in(frame).map(|brick| brick.id).collect::<Vec<_>>(), [a.id, b.id]);
        let moved = world.brick(b.id).unwrap();
        assert_eq!((moved.pos, moved.rot, moved.frame), (b.pos, b.rot, frame));
        let top = world.frame_to_world(frame, DVec3::new(0.0, 48.0, 0.0));
        assert_eq!(top, DVec3::new(200.0, 848.0, -400.0));
        assert_eq!(world.spawn_studio(DVec3::ZERO, DQuat::IDENTITY), Err(WorldError::EmptyStudio));
    }

    #[test]
    fn c_03_a_brick_joins_an_object_and_the_object_goes_with_its_last_brick() {
        let mut world = World::new();
        world.add_brick(init(Frame::Studio)).unwrap();
        let object = world.spawn_studio(DVec3::ZERO, DQuat::IDENTITY).unwrap();
        let frame = Frame::Object(object.id);
        world.add_brick(init(frame)).unwrap();
        let ids: Vec<_> = world.bricks_in(frame).map(|brick| brick.id).collect();
        let mut cursor = EventCursor::default();
        world.events_since(&mut cursor);
        for id in ids {
            world.remove_brick(id).unwrap();
        }
        assert!(world.object(object.id).is_none());
        let events = names(world.events_since(&mut cursor).unwrap());
        assert_eq!(events, ["removed", "removed", "object removed"]);
    }

    #[test]
    fn g_26_removes_a_full_object() {
        let mut world = World::new();
        world.add_brick(init(Frame::Studio)).unwrap();
        world.add_brick(init(Frame::Studio)).unwrap();
        let object = world.spawn_studio(DVec3::ZERO, DQuat::IDENTITY).unwrap();
        world.remove_object(object.id).unwrap();
        assert_eq!(world.bricks().count() + world.objects().count(), 0);
        let mut cursor = EventCursor::default();
        assert!(world.events_since(&mut cursor).is_none());
        assert_eq!(world.remove_object(object.id), Err(WorldError::UnknownObject(object.id)));
    }

    #[test]
    fn wld_05_keeps_changes_to_scenery_when_a_chunk_loads_again() {
        let mut world = World::new();
        let add = |world: &mut World, key: u64| {
            world.add_scenery(
                SceneryKey(key),
                PartIndex(1),
                ColorId::GRASS_GREEN,
                IVec3::ZERO,
                Rot::IDENTITY,
            )
        };
        let tree = add(&mut world, 1).unwrap();
        let bush = add(&mut world, 2).unwrap();
        assert!(add(&mut world, 1).is_none());
        assert_eq!((world.player_brick_count(), world.scenery_brick_count()), (0, 2));
        assert_eq!(world.revision(), 0, "scenery that loads is not a change to save");

        world.paint_brick(tree.id, ColorId::BROWN).unwrap();
        world.remove_brick(bush.id).unwrap();
        world.unload_scenery(tree.id).unwrap();
        assert_eq!(world.revision(), 2);

        assert_eq!(add(&mut world, 1).unwrap().color, ColorId::BROWN);
        assert!(add(&mut world, 2).is_none());
        assert!(world.snapshot().bricks.is_empty());
        let player = world.add_brick(init(Frame::World)).unwrap();
        assert_eq!(world.unload_scenery(player.id), Err(WorldError::NotScenery(player.id)));
    }

    #[test]
    fn saves_and_loads_all_data_of_the_player() {
        let mut world = World::new();
        world.add_brick(init(Frame::World)).unwrap();
        world.add_brick(init(Frame::Studio)).unwrap();
        let quat = DQuat::from_rotation_y(0.7);
        let object = world.spawn_studio(DVec3::new(1.5, 2.5, 3.5), quat).unwrap();
        world.add_brick(init(Frame::Studio)).unwrap();
        world.set_studio_front(3);
        let tree = world
            .add_scenery(
                SceneryKey(9),
                PartIndex(1),
                ColorId::GRASS_GREEN,
                IVec3::ZERO,
                Rot::IDENTITY,
            )
            .unwrap();
        world.remove_brick(tree.id).unwrap();

        let snapshot = world.snapshot();
        let mut copy = World::new();
        let mut cursor = EventCursor::default();
        copy.events_since(&mut cursor);
        copy.load(&snapshot).unwrap();
        assert!(copy.events_since(&mut cursor).is_none(), "readers build again after a load");
        assert_eq!(copy.snapshot(), snapshot);
        assert_eq!(copy.object(object.id).unwrap().quat, quat);
        assert!(
            copy.add_scenery(SceneryKey(9), PartIndex(1), ColorId::RED, IVec3::ZERO, Rot::IDENTITY)
                .is_none()
        );
        // New ids do not collide with loaded ids.
        let next = copy.add_brick(init(Frame::World)).unwrap();
        assert!(snapshot.bricks.iter().all(|brick| brick.id != next.id));
        assert!(snapshot.objects.iter().all(|o| o.id.0 != next.id.0));
    }

    #[test]
    fn a_bad_snapshot_does_not_change_the_store() {
        let mut world = World::new();
        let kept = world.add_brick(init(Frame::World)).unwrap();
        let brick = |id: u32, frame: Frame| Brick {
            id: BrickId(id),
            part: PartIndex(0),
            color: ColorId::RED,
            pos: IVec3::ZERO,
            rot: Rot::IDENTITY,
            frame,
            scenery: None,
        };
        let object =
            GameObject { id: ObjectId(5), pos: DVec3::ZERO, quat: DQuat::IDENTITY, front: 0 };
        let cases = [
            WorldSnapshot {
                bricks: vec![brick(1, Frame::Object(ObjectId(5)))],
                ..Default::default()
            },
            WorldSnapshot {
                bricks: vec![brick(1, Frame::World), brick(1, Frame::Studio)],
                ..Default::default()
            },
            WorldSnapshot { objects: vec![object], ..Default::default() },
            WorldSnapshot {
                objects: vec![object],
                bricks: vec![brick(5, Frame::Object(ObjectId(5)))],
                ..Default::default()
            },
        ];
        for snapshot in &cases {
            assert!(matches!(world.load(snapshot), Err(WorldError::BadSnapshot(_))));
            assert_eq!(world.brick(kept.id), Some(&kept));
        }
    }

    #[test]
    fn g_09_empties_the_studio_only_on_discard() {
        let mut world = World::new();
        world.add_brick(init(Frame::World)).unwrap();
        world.add_brick(init(Frame::Studio)).unwrap();
        world.set_studio_front(2);
        world.discard_studio();
        assert_eq!((world.frame_len(Frame::Studio), world.studio_front()), (0, 0));
        assert_eq!(world.player_brick_count(), 1);
    }
}
