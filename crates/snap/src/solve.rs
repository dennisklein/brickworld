//! The search for the pose of the held brick (`SnapEngine::solve`).
//!
//! 1. AIM. Automatic snap (SNP-09) takes the surface that the ray hits and moves
//!    out of it by half of the size of the held brick, as a player of a block game
//!    expects: a brick goes on the side of the thing that the crosshair is on.
//!    Manual snap (SNP-10) takes the point at the given distance on the ray. The
//!    result is the place where the center of the body of the held brick wants to be.
//! 2. CANDIDATES. Each pair of a connector of the held brick and a connector near
//!    the aim that fit together gives one pose. Positions are integers, so two pairs
//!    that give the same pose give exactly the same position.
//!    A pose is a candidate when its center is not farther than 2.5 studs from the
//!    aim, or when the aim is in the body of the brick: a long brick goes where it
//!    fits, for example between two walls or with its end at a wall.
//! 3. ORDER. The candidates are examined from the nearest to the aim outward. A
//!    candidate needs one or more contacts and no collision. The collision test costs
//!    the most, so it comes last and stops early.
//! 4. SELECTION. The pose of the frame before stays while it is almost as near as
//!    the nearest candidate. If not, the candidate with the most contacts among the
//!    nearest ones is the result.
//! 5. BESIDE THE SURFACE. A free pose near the aim whose center is behind the plane
//!    of the surface is a candidate also, if the brick reaches that plane and the
//!    player can see it. Thus a brick goes on the top of a wall when the crosshair is
//!    on the face of the wall near its top, which is the only part of the top that a
//!    player in front of a high wall can point at. A brick that is fully behind the
//!    plane is not a candidate: it does not hang below a roof that the player points
//!    at from above.
//! 6. PAST THE EDGE (SNP-07). With automatic snap, a brick that is on other bricks
//!    follows the crosshair past their edge, at the same height, while one stud or
//!    more holds it. See [`Engine::past_the_edge`].

use crate::engine::{Engine, point_to_object};
use crate::hash::FastSet;
use crate::index::FrameIndex;
use crate::shape::{Conn, Shape, inset, pocket_corners, stud_box, stud_has_room, stud_hits_box};
use brick_core::glam::{DVec3, IVec3};
use brick_core::math::{Aabb, Ray};
use brick_core::pack::ConnectorKind;
use brick_core::rot::Axis;
use brick_core::snap::SnapStatus;
use brick_core::snap::{SnapContext, SnapMode, SnapPose, SnapRequest, SnapResult, SnapSpace};
use brick_core::units::WORLD_HEIGHT_PLATES;
use brick_core::units::{CHUNK_STUDS, HALF_STUD, PLATE, REACH_STUDS, RENDER_DISTANCE_MAX};
use brick_core::units::{SNAP_DISTANCE_MAX_STUDS, SNAP_DISTANCE_MIN_STUDS, STUD, STUD_RADIUS};
use brick_core::world::Frame;

/// How far the center of the brick can be from the aim: 2.5 studs. A brick that is
/// longer can be farther away, while the aim is in its body.
const SEARCH: f64 = 2.5 * STUD as f64;
/// SNP-09: the pose of the frame before stays while it is not farther from the aim
/// than the nearest pose plus this length.
const STICKY: f64 = 4.0;
/// SNP-09: among the poses that are not farther from the aim than the nearest pose
/// plus this length, the one with the most contacts is the result.
const MANY: f64 = 6.0;
/// SNP-07: a pose past an edge wins only when the pose on the surface below the
/// crosshair is farther from it than this length. It is 2.5 studs, a little more
/// than 2 brick heights.
const EDGE: f64 = SEARCH;
/// G-13: the reach of automatic snap.
const REACH: f64 = (REACH_STUDS * STUD) as f64;
/// The largest distance at which a surface can show. A surface between the reach and
/// this distance gives `OutOfReach`.
const FAR: f64 = (RENDER_DISTANCE_MAX as i32 * CHUNK_STUDS * STUD) as f64;
/// Where the ghost shows when the ray hits nothing.
const FREE_DISTANCE: f64 = (12 * STUD) as f64;

/// A pose that the search found.
#[derive(Clone, Copy, Debug)]
struct Found {
    pos: IVec3,
    blocked: bool,
    contacts: u32,
    /// From the center of the body to the aim.
    distance: f64,
}

/// The surface that automatic snap starts from, in a frame.
struct Surface {
    frame: Frame,
    /// In the space of the frame.
    point: DVec3,
    normal: DVec3,
    /// From the start of the ray to the hit, which is the same in each space.
    distance: f64,
}

/// Which poses a search accepts.
#[derive(Clone, Copy)]
enum Limit<'a> {
    /// All poses near the aim: manual snap.
    Free,
    /// The center of the brick stays on the outer side of the surface. Thus the ghost
    /// never goes through the thing that the player points at, for example to hang
    /// below a roof when its top is blocked.
    InFront(&'a Surface),
    /// The same, and also free poses beside the surface: the brick reaches the plane
    /// of the surface, and the player can see it from this point of the world.
    InFrontOrSeen(&'a Surface, DVec3),
}

/// All that a candidate is examined against.
struct Scene<'a> {
    ctx: &'a SnapContext<'a>,
    frame: Frame,
    index: &'a FrameIndex,
    /// The connectors of terrain near the aim.
    ground: FastSet<Conn>,
    /// The connectors of bricks and terrain near the aim.
    targets: Vec<Conn>,
}

impl Scene<'_> {
    /// True when a brick or the terrain has this connector, and it is open.
    fn has(&self, kind: ConnectorKind, pos: IVec3, dir: Axis) -> bool {
        (self.index.has(kind, pos, dir) || self.ground.contains(&Conn { kind, pos, dir }))
            && !covered(self.index, &Conn { kind, pos, dir })
    }

    /// The number of connector pairs between the held brick at `pos` and the scene.
    /// A tube with its four studs is one pair (SNP-05).
    fn contacts(&self, held: &Shape, pos: IVec3) -> u32 {
        let mut count = 0;
        for conn in &held.conns {
            let (at, facing) = (pos + conn.pos, conn.dir.opposite());
            let corners = pocket_corners(conn.dir);
            match conn.kind {
                ConnectorKind::Socket => {
                    count += u32::from(self.has(ConnectorKind::Stud, at, facing));
                }
                ConnectorKind::Tube => {
                    let around =
                        |corner: &IVec3| self.has(ConnectorKind::Stud, at + *corner, facing);
                    count += u32::from(corners.iter().all(around));
                }
                ConnectorKind::Stud => {
                    count += u32::from(self.has(ConnectorKind::Socket, at, facing));
                    // Four studs of the held brick around a tube of the scene. This
                    // stud is the first corner, so each tube counts one time.
                    let center = conn.pos - corners[0];
                    let four =
                        |corner: &IVec3| held.has(ConnectorKind::Stud, center + *corner, conn.dir);
                    count += u32::from(
                        self.has(ConnectorKind::Tube, pos + center, facing)
                            && corners.iter().all(four),
                    );
                }
            }
        }
        count
    }

    /// True when the held brick at `pos` goes into a brick, into terrain or out of
    /// the world, or when a stud goes into a body that has no place for it.
    fn blocked(&self, held: &Shape, pos: IVec3, scratch: &mut Vec<u32>) -> bool {
        let (ctx, offset) = (self.ctx, pos.as_dvec3());
        let on_terrain = self.frame == Frame::World;
        let body = held.body.translated(offset);
        // G-17: bricks go from the bottom to the top of the world. The floor of the
        // studio is not a limit: there a brick collides only with the build (OBJ-06),
        // so the player can also build down from the first brick.
        let top = f64::from(WORLD_HEIGHT_PLATES * PLATE);
        if on_terrain && (body.min.y < 0.0 || body.max.y > top) {
            return true;
        }
        // Body against terrain and against the bodies of bricks.
        for part in &held.boxes {
            let part = part.translated(offset);
            if on_terrain && ctx.terrain.box_hits_terrain(&part) {
                return true;
            }
            let hit = self.index.query(&part, scratch).any(|entry| {
                ctx.pack
                    .get(entry.part)
                    .is_some_and(|def| entry.boxes(def).any(|other| other.overlaps(&part)))
            });
            if hit {
                return true;
            }
        }
        // A stud of the scene that goes into the held brick needs a socket or a tube
        // there, or room in the hollow side of the brick. This keeps a brick off
        // studs that are below its walls (G-14).
        let radius = DVec3::splat(f64::from(STUD_RADIUS));
        let near = Aabb::new(body.min - radius, body.max + radius);
        for stud in self.targets.iter().filter(|conn| conn.kind == ConnectorKind::Stud) {
            let local = stud.pos - pos;
            if near.contains(stud.pos.as_dvec3())
                && held.stud_hits_body(local, stud.dir)
                && held.refuses_stud(local, stud.dir)
            {
                return true;
            }
        }
        // The same for a stud of the held brick that goes into the scene. Terrain is
        // solid, so a stud goes into it only at a socket.
        for stud in held.conns.iter().filter(|conn| conn.kind == ConnectorKind::Stud) {
            let (at, facing) = (pos + stud.pos, stud.dir.opposite());
            let place = self.has(ConnectorKind::Socket, at, facing)
                || pocket_corners(stud.dir)
                    .iter()
                    .any(|corner| self.has(ConnectorKind::Tube, at + *corner, facing));
            if place {
                continue;
            }
            let around = stud_box(at, stud.dir);
            if on_terrain && ctx.terrain.box_hits_terrain(&around) {
                return true;
            }
            let refused = self.index.query(&around, scratch).any(|entry| {
                ctx.pack.get(entry.part).is_some_and(|def| {
                    entry.boxes(def).any(|other| stud_hits_box(at, stud.dir, &inset(&other)))
                        && !stud_has_room(at, stud.dir, entry.conns(def))
                })
            });
            if refused {
                return true;
            }
        }
        false
    }
}

impl Engine {
    /// The answer to one request. The index must be current.
    pub(crate) fn solve_request(&self, ctx: &SnapContext, request: &SnapRequest) -> SnapResult {
        let home = match request.space {
            SnapSpace::World => Frame::World,
            SnapSpace::Studio => Frame::Studio,
        };
        let result = |frame: Frame, pos: IVec3, status: SnapStatus, contacts: u32| SnapResult {
            status,
            pose: SnapPose { frame, pos, rot: request.rot },
            contacts,
        };
        let ray = &request.ray;
        let usable = ray.origin.is_finite() && ray.dir.is_finite() && ray.dir != DVec3::ZERO;
        let Some(def) = ctx.pack.get(request.part).filter(|_| usable) else {
            return result(home, ray.origin.round().as_ivec3(), SnapStatus::NoConnection, 0);
        };
        let held = Shape::new(def, request.rot);
        let free = |aim: DVec3| (aim - held.center()).round().as_ivec3();
        let found = |frame: Frame, found: Found| {
            let status = if found.blocked { SnapStatus::Blocked } else { SnapStatus::Ok };
            result(frame, found.pos, status, found.contacts)
        };
        // OBJ-05: the first brick of a build is free.
        if home == Frame::Studio && self.frame(Frame::Studio).is_none() {
            return result(home, first_brick(&held, request), SnapStatus::Ok, 0);
        }
        if let SnapMode::Manual { distance_studs } = request.mode {
            let studs = distance_studs.clamp(SNAP_DISTANCE_MIN_STUDS, SNAP_DISTANCE_MAX_STUDS);
            let aim = ray.at(studs * f64::from(STUD));
            let best = self
                .frames_near(home, aim, &held)
                .filter_map(|(frame, aim)| {
                    Some((frame, self.search(ctx, frame, &held, aim, Limit::Free, request)?))
                })
                .min_by(|a, b| rank(a, request).total_cmp(&rank(b, request)));
            return match best {
                Some((frame, best)) => found(frame, best),
                None => result(home, free(aim), SnapStatus::NoConnection, 0),
            };
        }
        let aim_of = |surface: &Surface| {
            surface.point + surface.normal * held.half().dot(surface.normal.abs())
        };
        let surface = self.surface(ctx, ray, REACH, request.space);
        let usual = surface.as_ref().map(|surface| {
            let aim = aim_of(surface);
            let limit = Limit::InFrontOrSeen(surface, ray.origin);
            (aim, self.search(ctx, surface.frame, &held, aim, limit, request))
        });
        if let Some(over) = self.past_the_edge(ctx, home, &held, request, surface.as_ref()) {
            // The pose on the surface below the crosshair wins when it is near: the
            // ghost goes down a small step at once. It also wins on an object, which
            // is a different thing than the bricks that hold the held brick.
            let usual_wins =
                surface.as_ref().zip(usual.as_ref()).is_some_and(|(surface, usual)| {
                    let near =
                        |found: Found| found.pos.as_dvec3().distance(over.pos.as_dvec3()) <= EDGE;
                    surface.frame != home
                        || usual.1.is_some_and(|found| !found.blocked && near(found))
                });
            if !usual_wins {
                return found(home, over);
            }
        }
        if let Some((surface, (aim, best))) = surface.as_ref().zip(usual) {
            return match best {
                Some(best) => found(surface.frame, best),
                None => result(surface.frame, free(aim), SnapStatus::NoConnection, 0),
            };
        }
        // G-13: a surface that is too far away.
        if let Some(surface) = self.surface(ctx, ray, FAR, request.space) {
            return result(surface.frame, free(aim_of(&surface)), SnapStatus::OutOfReach, 0);
        }
        // Nothing. In the studio the ghost stays on the floor.
        let aim = match floor_point(ray).filter(|_| home == Frame::Studio) {
            Some(point) => point + DVec3::Y * held.half().y,
            None => ray.at(FREE_DISTANCE),
        };
        result(home, free(aim), SnapStatus::NoConnection, 0)
    }

    /// The surface that the ray hits first: terrain, or the body or a stud of a brick.
    ///
    /// Two small surfaces count as the surface next to them, so the aim does not jump
    /// when the ray goes across them. A stud counts as the surface that it stands on.
    /// The side of the top block of a terrain column counts as the top of that block:
    /// a hill is a stair with steps of 1 plate, and a ray hits the sides of the steps
    /// as often as their tops. This applies only when the camera is above that top,
    /// so a brick never goes on a top that the player cannot see.
    fn surface(&self, ctx: &SnapContext, ray: &Ray, max: f64, space: SnapSpace) -> Option<Surface> {
        let brick = self.cast(ctx.pack, ray, max, space);
        let terrain = (space == SnapSpace::World).then(|| ctx.terrain.raycast(ray, max)).flatten();
        if let Some(hit) = terrain
            && brick.is_none_or(|brick| hit.distance <= brick.t)
        {
            let side = hit.face != Axis::PY && hit.face != Axis::NY;
            let top = f64::from((hit.cell.y + 1) * PLATE);
            if side && ray.origin.y > top && ctx.terrain.block(hit.cell + IVec3::Y).is_empty() {
                // The point above the hit, half a stud into the block: where the
                // stud of the block is.
                let inward = hit.point - hit.face.vector().as_dvec3() * f64::from(HALF_STUD);
                let point = DVec3::new(inward.x, top, inward.z);
                let (frame, distance) = (Frame::World, hit.distance);
                return Some(Surface { frame, point, normal: DVec3::Y, distance });
            }
            let normal = hit.face.vector().as_dvec3();
            let (frame, distance) = (Frame::World, hit.distance);
            return Some(Surface { frame, point: hit.point, normal, distance });
        }
        let hit = brick?;
        let (frame, distance) = (hit.frame, hit.t);
        Some(match hit.stud {
            Some((base, dir)) => {
                let normal = dir.vector().as_dvec3();
                let above = (hit.point - base.as_dvec3()).dot(normal);
                Surface { frame, point: hit.point - normal * above, normal, distance }
            }
            None => Surface { frame, point: hit.point, normal: hit.normal, distance },
        })
    }

    /// SNP-07: the pose of a brick that the player moves past the edge of the bricks
    /// that hold it, so a long brick can hold on only its end studs.
    ///
    /// The pose of the frame before is on studs of other bricks, or hangs below them.
    /// The flat side where they touch continues as an invisible surface. When the ray
    /// goes through it before it hits a thing, the brick stays at that height and
    /// follows the crosshair, while it has a contact and nothing is in its way. Past
    /// that, the result is `None` and the usual search has its turn.
    ///
    /// Terrain does not hold a brick in this way: on a hill, each step would be an edge.
    fn past_the_edge(
        &self,
        ctx: &SnapContext,
        home: Frame,
        held: &Shape,
        request: &SnapRequest,
        hit: Option<&Surface>,
    ) -> Option<Found> {
        let previous = request.previous.filter(|p| p.frame == home && p.rot == request.rot)?;
        let index = self.frame(home)?;
        // A connector of the held brick that a brick holds, and the way out of that brick.
        let (point, normal) = held.conns.iter().find_map(|conn| {
            let (at, facing) = (previous.pos + conn.pos, conn.dir.opposite());
            let holds = match conn.kind {
                ConnectorKind::Socket => index.has(ConnectorKind::Stud, at, facing),
                ConnectorKind::Stud => index.has(ConnectorKind::Socket, at, facing),
                ConnectorKind::Tube => pocket_corners(conn.dir)
                    .iter()
                    .all(|corner| index.has(ConnectorKind::Stud, at + *corner, facing)),
            };
            holds.then(|| (at.as_dvec3(), facing.vector().as_dvec3()))
        })?;
        // The player looks at the side of the surface where the held brick is.
        let ray = &request.ray;
        let toward = ray.dir.dot(normal);
        if toward > -1e-6 {
            return None;
        }
        let distance = (point - ray.origin).dot(normal) / toward;
        // A thing that the ray hits first is the target, also the bricks that hold
        // the held brick: then the usual search gives the same height.
        let limit = hit.map_or(REACH, |hit| hit.distance);
        if distance <= 0.0 || distance >= limit - 1.0 || distance > REACH {
            return None;
        }
        let surface = Surface { frame: home, point: ray.at(distance), normal, distance };
        let aim = surface.point + normal * held.half().dot(normal.abs());
        let front = Limit::InFront(&surface);
        self.search(ctx, home, held, aim, front, request).filter(|found| !found.blocked)
    }

    /// True when the player at `eye` can see the held brick at `pos` of a frame: no
    /// block and no brick is in front of the center of the brick, or in front of the
    /// center of one of its sides that look at the player. The brick is free, so a
    /// thing behind such a point does not hide it.
    fn sees(
        &self,
        ctx: &SnapContext,
        space: SnapSpace,
        eye: DVec3,
        frame: Frame,
        held: &Shape,
        pos: IVec3,
    ) -> bool {
        let (center, half) = (pos.as_dvec3() + held.center(), held.half());
        let to_world = |point: DVec3| match frame {
            Frame::Object(id) => self.object(id).map_or(point, |object| object.to_world(point)),
            Frame::World | Frame::Studio => point,
        };
        let clear = |point: DVec3| {
            let toward = to_world(point) - eye;
            let distance = toward.length();
            if distance < 1.0 {
                return true;
            }
            let ray = Ray { origin: eye, dir: toward / distance };
            // The point is on the brick, which touches other bricks.
            let max = distance - 1.0;
            self.cast(ctx.pack, &ray, max, space).is_none()
                && (space == SnapSpace::Studio || ctx.terrain.raycast(&ray, max).is_none())
        };
        let eye_in_frame = match frame {
            Frame::Object(id) => self.object(id).map_or(eye, |object| point_to_object(object, eye)),
            Frame::World | Frame::Studio => eye,
        };
        let sides = (0..3).filter_map(|i| {
            let out = eye_in_frame[i] - center[i];
            let mut offset = DVec3::ZERO;
            offset[i] = half[i].copysign(out);
            (out.abs() > half[i]).then_some(center + offset)
        });
        std::iter::once(center).chain(sides).any(clear)
    }

    /// The frames that have bricks near a point of the world or of the studio, each
    /// one with the point in its own space. The world is always one of them, because
    /// it also has terrain.
    fn frames_near<'a>(
        &'a self,
        home: Frame,
        aim: DVec3,
        held: &Shape,
    ) -> impl Iterator<Item = (Frame, DVec3)> + use<'a> {
        let reach = reach(held);
        let objects = self.objects().filter(move |_| home == Frame::World).filter_map(move |o| {
            let (frame, local) = (Frame::Object(o.id), point_to_object(o, aim));
            let extent = self.frame(frame)?.extent()?;
            Aabb::new(extent.min - reach, extent.max + reach)
                .contains(local)
                .then_some((frame, local))
        });
        std::iter::once((home, aim)).chain(objects)
    }

    /// The best pose in one frame for a brick whose center wants to be at `aim`.
    /// `None`: no pose near the aim has a contact.
    ///
    /// `limit` tells which poses the search accepts.
    fn search(
        &self,
        ctx: &SnapContext,
        frame: Frame,
        held: &Shape,
        aim: DVec3,
        limit: Limit,
        request: &SnapRequest,
    ) -> Option<Found> {
        let empty = FrameIndex::default();
        let index = self.frame(frame).unwrap_or(&empty);
        if frame != Frame::World && index.len() == 0 {
            return None;
        }
        // All poses that the search can return have their connectors in this box.
        let (half, reach) = (held.half(), reach(held));
        let region = Aabb::new(aim - reach, aim + reach);
        let mut scratch = Vec::new();
        let mut scene =
            Scene { ctx, frame, index, ground: FastSet::default(), targets: Vec::new() };
        for entry in index.query(&region, &mut scratch) {
            if let Some(def) = ctx.pack.get(entry.part) {
                let inside =
                    |conn: &Conn| region.contains(conn.pos.as_dvec3()) && !covered(index, conn);
                scene.targets.extend(entry.conns(def).filter(inside));
            }
        }
        if frame == Frame::World {
            let mut ground = Vec::new();
            ctx.terrain.connectors(&region, &mut ground);
            let ground = ground.into_iter().map(Conn::from).filter(|conn| !covered(index, conn));
            scene.ground.extend(ground.clone());
            scene.targets.extend(ground);
        }

        // One pose for each pair of connectors that fit together.
        let ideal = aim - held.center();
        let mut candidates: Vec<(f64, IVec3)> = Vec::new();
        let (surface, eye, long) = match limit {
            Limit::Free => (None, None, true),
            Limit::InFront(surface) => (Some(surface), None, false),
            Limit::InFrontOrSeen(surface, eye) => (Some(surface), Some(eye), true),
        };
        let behind = |pos: IVec3| {
            surface.is_some_and(|surface| {
                (pos.as_dvec3() + held.center() - surface.point).dot(surface.normal) <= -0.01
            })
        };
        let mut add = |pos: IVec3| {
            let offset = pos.as_dvec3() - ideal;
            let distance = offset.length_squared();
            // The brick is near the aim, or it is a long brick that has the aim in its
            // body. Thus a brick that fits between two walls in one place only goes
            // there from each point between the walls. Past an edge, the brick stays
            // near the crosshair (SNP-07).
            let near = distance <= SEARCH * SEARCH || (long && offset.abs().cmple(half).all());
            if near && (eye.is_some() || !behind(pos)) {
                candidates.push((distance, pos));
            }
        };
        for mine in &held.conns {
            let corners = pocket_corners(mine.dir);
            for other in scene.targets.iter().filter(|other| other.dir == mine.dir.opposite()) {
                let pos = other.pos - mine.pos;
                match (mine.kind, other.kind) {
                    (ConnectorKind::Socket, ConnectorKind::Stud)
                    | (ConnectorKind::Stud, ConnectorKind::Socket) => add(pos),
                    // A stud at a corner of a pocket (SNP-05).
                    (ConnectorKind::Tube, ConnectorKind::Stud)
                    | (ConnectorKind::Stud, ConnectorKind::Tube) => {
                        corners.iter().for_each(|corner| add(pos + *corner));
                    }
                    _ => {}
                }
            }
        }
        candidates.sort_unstable_by(|a, b| {
            a.0.total_cmp(&b.0).then_with(|| a.1.to_array().cmp(&b.1.to_array()))
        });
        candidates.dedup_by_key(|candidate| candidate.1);

        // A pose beside the surface reaches the plane of the surface: the brick is next
        // to the thing that the player points at, not behind it.
        let reaches = |pos: IVec3| {
            surface.is_some_and(|surface| {
                let front = pos.as_dvec3() + held.center() - surface.point
                    + surface.normal * held.half().dot(surface.normal.abs());
                front.dot(surface.normal) > -0.01
            })
        };
        let mut valid: Vec<Found> = Vec::new();
        let mut blocked: Option<Found> = None;
        for (distance, pos) in candidates {
            let distance = distance.sqrt();
            if valid.first().is_some_and(|first| distance > first.distance + STICKY.max(MANY)) {
                break;
            }
            let contacts = scene.contacts(held, pos);
            if contacts == 0 {
                continue;
            }
            let beside = behind(pos);
            if beside && !reaches(pos) {
                continue;
            }
            if scene.blocked(held, pos, &mut scratch) {
                // The player sees what is in the way at the surface, not beside it.
                if !beside {
                    blocked.get_or_insert(Found { pos, blocked: true, contacts, distance });
                }
            } else if !beside
                || eye.is_some_and(|eye| self.sees(ctx, request.space, eye, frame, held, pos))
            {
                valid.push(Found { pos, blocked: false, contacts, distance });
            }
        }
        let Some(nearest) = valid.first().map(|first| first.distance) else {
            return blocked;
        };
        // SNP-09: the ghost does not jump between options.
        let previous = request.previous.filter(|p| p.frame == frame && p.rot == request.rot);
        if let Some(previous) = previous
            && let Some(same) = valid.iter().find(|found| found.pos == previous.pos)
            && same.distance <= nearest + STICKY
        {
            return Some(*same);
        }
        // SNP-09: prefer many studs. Then the nearest pose.
        valid.into_iter().filter(|found| found.distance <= nearest + MANY).max_by(|a, b| {
            a.contacts
                .cmp(&b.contacts)
                .then_with(|| b.distance.total_cmp(&a.distance))
                .then_with(|| b.pos.to_array().cmp(&a.pos.to_array()))
        })
    }
}

/// How far from the aim a connector of a pose can be that the search accepts: the
/// center of the brick is not farther from the aim than 2.5 studs or, for a long
/// brick, than half of its size.
fn reach(held: &Shape) -> DVec3 {
    let half = held.half();
    half + half.max(DVec3::splat(SEARCH)) + DVec3::splat(f64::from(STUD))
}

/// SNP-02: true for a stud that is in the socket of a brick, and for a socket with a
/// stud of a brick in it. A pose that uses such a connector is always blocked, and its
/// ghost would show in the bricks.
fn covered(index: &FrameIndex, conn: &Conn) -> bool {
    let other = match conn.kind {
        ConnectorKind::Stud => ConnectorKind::Socket,
        ConnectorKind::Socket => ConnectorKind::Stud,
        ConnectorKind::Tube => return false,
    };
    index.has(other, conn.pos, conn.dir.opposite())
}

/// The order of the results of manual snap in more than one frame: a free pose
/// before a blocked one, then the nearest, where the pose of the frame before
/// gets a small advantage.
fn rank((frame, found): &(Frame, Found), request: &SnapRequest) -> f64 {
    let previous = SnapPose { frame: *frame, pos: found.pos, rot: request.rot };
    let sticky = if request.previous == Some(previous) { STICKY } else { 0.0 };
    found.distance - sticky + if found.blocked { 2.0 * SEARCH } else { 0.0 }
}

/// Where the ray hits the floor of the studio (y = 0).
fn floor_point(ray: &Ray) -> Option<DVec3> {
    let t = (ray.dir.y < -1e-9).then(|| -ray.origin.y / ray.dir.y)?;
    (0.0..=REACH).contains(&t).then(|| ray.at(t))
}

/// OBJ-05: the position of the first brick of a build. It stands on the floor where
/// the ray hits the floor. With manual snap, or when the ray does not hit the floor,
/// it is at the aim point. Its first connector is on the stud grid of the floor.
fn first_brick(held: &Shape, request: &SnapRequest) -> IVec3 {
    let ray = &request.ray;
    let (center, on_floor) = match (request.mode, floor_point(ray)) {
        (SnapMode::Manual { distance_studs }, _) => {
            let studs = distance_studs.clamp(SNAP_DISTANCE_MIN_STUDS, SNAP_DISTANCE_MAX_STUDS);
            (ray.at(studs * f64::from(STUD)), false)
        }
        (SnapMode::Auto, Some(point)) => (point + DVec3::Y * held.half().y, true),
        (SnapMode::Auto, None) => (ray.at(FREE_DISTANCE), false),
    };
    let ideal = center - held.center();
    let anchor = held.conns.first().map_or(IVec3::ZERO, |conn| conn.pos);
    // A stud of the grid is in the center of a cell, as on terrain.
    let on_grid = |value: f64, anchor: i32| {
        let cell = ((value + f64::from(anchor - HALF_STUD)) / f64::from(STUD)).round() as i32;
        cell * STUD + HALF_STUD - anchor
    };
    // The first brick is never below the floor.
    let bottom = if on_floor {
        0.0
    } else {
        (((ideal.y + held.body.min.y) / f64::from(PLATE)).round() * f64::from(PLATE)).max(0.0)
    };
    IVec3::new(
        on_grid(ideal.x, anchor.x),
        (bottom - held.body.min.y).round() as i32,
        on_grid(ideal.z, anchor.z),
    )
}
