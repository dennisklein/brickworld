//! The shape of a brick in one direction, and the geometry tests of the engine.
//!
//! All boxes here are in the frame of the brick, with the brick origin at 0. A caller
//! moves them by the position of the brick.

use crate::hash::FastSet;
use brick_core::glam::{DVec3, IVec3};
use brick_core::math::{Aabb, Ray};
use brick_core::pack::{BrickDef, Connector, ConnectorKind};
use brick_core::rot::{Axis, Rot};
use brick_core::units::{HALF_STUD, STUD, STUD_HEIGHT, STUD_RADIUS};

/// How much smaller a collision box is in a test, on each side. Thus bricks that touch
/// do not collide, also when the boxes of a real brick are not exact.
pub(crate) const INSET: f64 = 0.5;

/// A connector in a frame. This is [`Connector`] with a short name and `Hash`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Conn {
    pub kind: ConnectorKind,
    pub pos: IVec3,
    pub dir: Axis,
}

impl Conn {
    /// The connector of a brick with this pose, in the frame of the brick.
    pub fn placed(connector: &Connector, pos: IVec3, rot: Rot) -> Self {
        Self {
            kind: connector.kind,
            pos: pos + rot.apply(connector.pos),
            dir: rot.apply_axis(connector.dir),
        }
    }
}

impl From<Connector> for Conn {
    fn from(c: Connector) -> Self {
        Self { kind: c.kind, pos: c.pos, dir: c.dir }
    }
}

/// A box of a brick after the rotation of the brick.
pub(crate) fn rotate_box(rot: Rot, b: &Aabb) -> Aabb {
    let (p, q) = (rot.apply_f64(b.min), rot.apply_f64(b.max));
    Aabb::new(p.min(q), p.max(q))
}

/// The box for a collision test: smaller by [`INSET`] on each side. A very thin box
/// keeps half of its size.
pub(crate) fn inset(b: &Aabb) -> Aabb {
    let step = ((b.max - b.min) * 0.25).min(DVec3::splat(INSET));
    Aabb::new(b.min + step, b.max - step)
}

/// The index (0, 1 or 2) of the coordinate that a signed axis is on.
pub(crate) fn axis_index(axis: Axis) -> usize {
    axis as usize / 2
}

/// SNP-05: from the center of a tube to the four studs around it. The studs are at
/// the corners of a square of one stud, across the direction of the tube.
pub(crate) fn pocket_corners(dir: Axis) -> [IVec3; 4] {
    let i = axis_index(dir);
    let (mut u, mut v) = (IVec3::ZERO, IVec3::ZERO);
    u[(i + 1) % 3] = HALF_STUD;
    v[(i + 2) % 3] = HALF_STUD;
    [u + v, u - v, v - u, -u - v]
}

/// The part of the ray that is in the box, as two distances. The start is not below 0.
pub(crate) fn ray_span(ray: &Ray, b: &Aabb) -> Option<(f64, f64)> {
    let (mut t_in, mut t_out) = (0.0f64, f64::INFINITY);
    for i in 0..3 {
        let (o, d) = (ray.origin[i], ray.dir[i]);
        if d.abs() < 1e-12 {
            if o < b.min[i] || o > b.max[i] {
                return None;
            }
            continue;
        }
        let (t0, t1) = ((b.min[i] - o) / d, (b.max[i] - o) / d);
        t_in = t_in.max(t0.min(t1));
        t_out = t_out.min(t0.max(t1));
    }
    (t_in <= t_out).then_some((t_in, t_out))
}

/// Where the ray goes into the box: the distance and the side. A ray that starts in
/// the box does not hit it, so a camera in a brick sees out of it.
pub(crate) fn ray_box(ray: &Ray, b: &Aabb) -> Option<(f64, Axis)> {
    let (mut t_in, mut t_out) = (f64::NEG_INFINITY, f64::INFINITY);
    let mut side = None;
    for i in 0..3 {
        let (o, d) = (ray.origin[i], ray.dir[i]);
        if d.abs() < 1e-12 {
            // A ray in the plane of a side is in the box. If not, a ray in the plane
            // between two bricks that touch goes through the wall that they make.
            if o < b.min[i] || o > b.max[i] {
                return None;
            }
            continue;
        }
        let (t0, t1) = ((b.min[i] - o) / d, (b.max[i] - o) / d);
        // A ray along +axis comes in through the side that looks along -axis.
        let near = Axis::ALL[i * 2 + usize::from(d > 0.0)];
        if t0.min(t1) > t_in {
            t_in = t0.min(t1);
            side = Some(near);
        }
        t_out = t_out.min(t0.max(t1));
    }
    if t_in < 0.0 || t_in > t_out {
        return None;
    }
    side.map(|side| (t_in, side))
}

/// Where the ray hits a stud: the distance and the direction out of the surface. The
/// stud is a cylinder from `base` along `dir`. Its end at the base is not a surface.
pub(crate) fn ray_stud(ray: &Ray, base: IVec3, dir: Axis) -> Option<(f64, DVec3)> {
    let axis = dir.vector().as_dvec3();
    let (radius, height) = (f64::from(STUD_RADIUS), f64::from(STUD_HEIGHT));
    let from = ray.origin - base.as_dvec3();
    let (from_along, dir_along) = (from.dot(axis), ray.dir.dot(axis));
    let (from_across, dir_across) = (from - axis * from_along, ray.dir - axis * dir_along);
    let mut best: Option<(f64, DVec3)> = None;
    // The wall of the cylinder.
    let a = dir_across.length_squared();
    if a > 1e-12 {
        let b = from_across.dot(dir_across);
        let c = from_across.length_squared() - radius * radius;
        let disc = b * b - a * c;
        if disc >= 0.0 {
            let t = (-b - disc.sqrt()) / a;
            let along = from_along + t * dir_along;
            if t >= 0.0 && (0.0..=height).contains(&along) {
                best = Some((t, (from_across + dir_across * t) / radius));
            }
        }
    }
    // The cap.
    if dir_along < -1e-12 {
        let t = (height - from_along) / dir_along;
        let across = from_across + dir_across * t;
        if t >= 0.0
            && across.length_squared() <= radius * radius
            && best.is_none_or(|(wall, _)| t < wall)
        {
            best = Some((t, axis));
        }
    }
    best
}

/// True when a stud goes into the box. Only a touch is not sufficient.
pub(crate) fn stud_hits_box(base: IVec3, dir: Axis, b: &Aabb) -> bool {
    let i = axis_index(dir);
    let base = base.as_dvec3();
    let end = base[i] + f64::from(dir.vector()[i] * STUD_HEIGHT);
    if base[i].min(end) >= b.max[i] || base[i].max(end) <= b.min[i] {
        return false;
    }
    // A circle against a rectangle, in the plane across the stud.
    let (u, v) = ((i + 1) % 3, (i + 2) % 3);
    let du = base[u] - base[u].clamp(b.min[u], b.max[u]);
    let dv = base[v] - base[v].clamp(b.min[v], b.max[v]);
    let radius = f64::from(STUD_RADIUS);
    du * du + dv * dv < radius * radius
}

/// The box around a stud, a little smaller, for a test against terrain.
pub(crate) fn stud_box(base: IVec3, dir: Axis) -> Aabb {
    let i = axis_index(dir);
    let mut half = DVec3::splat(f64::from(STUD_RADIUS));
    half[i] = 0.0;
    let base = base.as_dvec3();
    let end = base + dir.vector().as_dvec3() * f64::from(STUD_HEIGHT);
    inset(&Aabb::new(base.min(end) - half, base.max(end) + half))
}

/// The held brick in the direction that the player gave it.
pub(crate) struct Shape {
    /// The collision boxes, each one smaller by [`INSET`].
    pub boxes: Vec<Aabb>,
    /// All connectors.
    pub conns: Vec<Conn>,
    /// The connectors again, for a quick "is there one".
    set: FastSet<Conn>,
    /// The box around the collision boxes in true size: the body without studs.
    pub body: Aabb,
}

impl Shape {
    /// The shape of a brick with this direction.
    pub fn new(def: &BrickDef, rot: Rot) -> Self {
        let full: Vec<Aabb> = def.collision.iter().map(|b| rotate_box(rot, b)).collect();
        let body = full
            .iter()
            .copied()
            .reduce(|a, b| Aabb::new(a.min.min(b.min), a.max.max(b.max)))
            .unwrap_or(Aabb::new(DVec3::ZERO, DVec3::ZERO));
        let conns: Vec<Conn> =
            def.connectors.iter().map(|c| Conn::placed(c, IVec3::ZERO, rot)).collect();
        Self {
            boxes: full.iter().map(inset).collect(),
            set: conns.iter().copied().collect(),
            conns,
            body,
        }
    }

    /// The center of the body.
    pub fn center(&self) -> DVec3 {
        (self.body.min + self.body.max) * 0.5
    }

    /// Half of the size of the body.
    pub fn half(&self) -> DVec3 {
        (self.body.max - self.body.min) * 0.5
    }

    /// True when the brick has this connector.
    pub fn has(&self, kind: ConnectorKind, pos: IVec3, dir: Axis) -> bool {
        self.set.contains(&Conn { kind, pos, dir })
    }

    /// True when a stud of a different brick has a place in this brick: a socket
    /// that receives it, or a tube that it stands next to.
    pub fn accepts_stud(&self, base: IVec3, dir: Axis) -> bool {
        let facing = dir.opposite();
        self.has(ConnectorKind::Socket, base, facing)
            || pocket_corners(dir)
                .iter()
                .any(|corner| self.has(ConnectorKind::Tube, base + *corner, facing))
    }

    /// True when a stud goes into the body.
    pub fn stud_hits_body(&self, base: IVec3, dir: Axis) -> bool {
        self.boxes.iter().any(|b| stud_hits_box(base, dir, b))
    }

    /// True when a stud that goes into the body has no place there.
    pub fn refuses_stud(&self, base: IVec3, dir: Axis) -> bool {
        !self.accepts_stud(base, dir) && !stud_has_room(base, dir, self.conns.iter().copied())
    }
}

/// True when a stud that is in no socket has room in the hollow side of a brick with
/// these connectors.
///
/// The collision boxes of a brick fill the hollow side that has its sockets, and a
/// stud of the stud field below a dish, a tree or a wing is in that filled space
/// without harm. So a stud has room when it is in the plane of the sockets, on the
/// grid of one of them, and one stud or more away from each socket and tube. Nearer
/// than that, it is in the wall around a socket (G-14). Off the grid it can be in
/// an outer wall, for example the stud of a jumper below the glass of a windscreen.
/// A brick without a socket in that plane has plastic there, for example a brick on
/// its side.
pub(crate) fn stud_has_room(base: IVec3, dir: Axis, conns: impl Iterator<Item = Conn>) -> bool {
    let (i, facing) = (axis_index(dir), dir.opposite());
    let mut on_grid = false;
    for conn in conns {
        if conn.kind == ConnectorKind::Stud || conn.dir != facing || conn.pos[i] != base[i] {
            continue;
        }
        let offset = conn.pos - base;
        if offset.length_squared() < STUD * STUD {
            return false;
        }
        on_grid |= offset % STUD == IVec3::ZERO;
    }
    on_grid
}

#[cfg(test)]
mod tests {
    use super::*;
    use brick_core::units::BRICK;

    fn ray(from: [f64; 3], to: [f64; 3]) -> Ray {
        let (from, to) = (DVec3::from(from), DVec3::from(to));
        Ray { origin: from, dir: (to - from).normalize() }
    }

    #[test]
    fn a_ray_hits_the_near_side_of_a_box() {
        let b = Aabb::new(DVec3::new(-10.0, -24.0, -10.0), DVec3::new(10.0, 0.0, 10.0));
        let (t, side) = ray_box(&ray([0.0, 50.0, 0.0], [0.0, 0.0, 0.0]), &b).unwrap();
        assert_eq!((t, side), (50.0, Axis::PY));
        let (t, side) = ray_box(&ray([-30.0, -12.0, 0.0], [0.0, -12.0, 0.0]), &b).unwrap();
        assert_eq!((t, side), (20.0, Axis::NX));
        assert!(ray_box(&ray([0.0, 50.0, 0.0], [0.0, 100.0, 0.0]), &b).is_none());
        assert!(ray_box(&ray([11.0, 50.0, 0.0], [11.0, 0.0, 0.0]), &b).is_none());
        // From the inside the box is open.
        assert!(ray_box(&ray([0.0, -12.0, 0.0], [0.0, 50.0, 0.0]), &b).is_none());
        assert_eq!(ray_span(&ray([0.0, -12.0, 0.0], [0.0, 50.0, 0.0]), &b), Some((0.0, 12.0)));
    }

    #[test]
    fn prt_07_a_ray_in_the_plane_between_two_boxes_hits_them() {
        let left = Aabb::from_ints(IVec3::new(-20, 0, -10), IVec3::new(0, 24, 10));
        let right = Aabb::from_ints(IVec3::new(0, 0, -10), IVec3::new(20, 24, 10));
        // The ray has x = 0 and no x component: it is in the plane where the boxes touch.
        let between = ray([0.0, 50.0, 100.0], [0.0, 12.0, 10.0]);
        for body in [left, right] {
            let (t, side) = ray_box(&between, &body).expect("the ray hits the wall");
            assert_eq!(side, Axis::PZ);
            assert!((between.at(t).z - 10.0).abs() < 1e-9);
        }
        // Beside the plane of a side, the ray does not hit.
        let beside = ray([0.001, 50.0, 100.0], [0.001, 12.0, 10.0]);
        assert!(ray_box(&beside, &left).is_none());
    }

    #[test]
    fn a_ray_hits_the_cap_and_the_wall_of_a_stud() {
        let (t, normal) =
            ray_stud(&ray([0.0, 50.0, 0.0], [0.0, 0.0, 0.0]), IVec3::ZERO, Axis::PY).unwrap();
        assert_eq!((t, normal), (46.0, DVec3::Y));
        let (t, normal) =
            ray_stud(&ray([-30.0, 2.0, 0.0], [0.0, 2.0, 0.0]), IVec3::ZERO, Axis::PY).unwrap();
        assert!((t - 24.0).abs() < 1e-9 && normal.distance(DVec3::NEG_X) < 1e-9);
        // Above the stud, and next to it.
        assert!(
            ray_stud(&ray([-30.0, 5.0, 0.0], [0.0, 5.0, 0.0]), IVec3::ZERO, Axis::PY).is_none()
        );
        assert!(ray_stud(&ray([7.0, 50.0, 0.0], [7.0, 0.0, 0.0]), IVec3::ZERO, Axis::PY).is_none());
        // A stud on the side of a brick.
        let side = ray_stud(&ray([0.0, 0.0, 50.0], [0.0, 0.0, 0.0]), IVec3::Z * 10, Axis::PZ);
        assert_eq!(side, Some((36.0, DVec3::Z)));
    }

    #[test]
    fn a_stud_goes_into_a_box_only_with_its_round_shape() {
        let body = Aabb::new(DVec3::new(-10.0, 0.0, -10.0), DVec3::new(10.0, 24.0, 10.0));
        assert!(stud_hits_box(IVec3::ZERO, Axis::PY, &body));
        assert!(stud_hits_box(IVec3::new(10, 0, 10), Axis::PY, &body));
        // The stud of the next cell touches nothing.
        assert!(!stud_hits_box(IVec3::new(20, 0, 0), Axis::PY, &body));
        // The corner of the box is 5.6 from the center of this stud: it is in the circle.
        assert!(stud_hits_box(IVec3::new(14, 0, 14), Axis::PY, &body));
        // Here it is 7.1 away: the square around the stud would hit, the circle does not.
        assert!(!stud_hits_box(IVec3::new(15, 0, 15), Axis::PY, &body));
        // A stud below the box that points down.
        assert!(!stud_hits_box(IVec3::ZERO, Axis::NY, &body));
        assert!(stud_hits_box(IVec3::new(0, 26, 0), Axis::NY, &body));
    }

    #[test]
    fn g_14_a_stud_has_room_only_away_from_the_sockets_of_a_hollow_side() {
        let socket = |x: i32, z: i32| Conn {
            kind: ConnectorKind::Socket,
            pos: IVec3::new(x, -BRICK, z),
            dir: Axis::NY,
        };
        let corners = [socket(-10, -10), socket(10, -10), socket(-10, 10), socket(10, 10)];
        let room = |x: i32, y: i32, z: i32, dir: Axis| {
            stud_has_room(IVec3::new(x, y, z), dir, corners.iter().copied())
        };
        // One stud away from the nearest socket, in the plane of the sockets.
        assert!(room(30, -BRICK, 10, Axis::PY));
        // Between two sockets, and in the center of the four.
        assert!(!room(20, -BRICK, 0, Axis::PY));
        assert!(!room(0, -BRICK, 0, Axis::PY));
        // Half a stud off the grid of the sockets, where a wall can be.
        assert!(!room(40, -BRICK, 0, Axis::PY));
        assert!(!room(30, -BRICK, 20, Axis::PY));
        // Not in the plane of the sockets, and from a side that has no sockets.
        assert!(!room(30, -BRICK + 4, 10, Axis::PY));
        assert!(!room(30, -BRICK, 10, Axis::NY));
        assert!(!room(30, -BRICK, 10, Axis::PX));
    }

    #[test]
    fn the_corners_of_a_pocket_are_across_the_tube() {
        for dir in Axis::ALL {
            let corners = pocket_corners(dir);
            assert_eq!(corners.iter().copied().sum::<IVec3>(), IVec3::ZERO);
            for corner in corners {
                assert_eq!(corner.dot(dir.vector()), 0);
                assert_eq!(corner.abs().element_sum(), 2 * HALF_STUD);
            }
        }
    }
}
