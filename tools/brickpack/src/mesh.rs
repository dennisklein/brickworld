//! Makes the meshes of a brick: the full shape, and the simple shape for bricks that
//! are far away (VIS-07).

use crate::ldraw::{BODY_COLOR, Role, Shape, rgb, to_brick_space};
use crate::raster::{View, rasterize};
use brick_core::glam::{DVec2, DVec3, I64Vec3, IVec3};
use brick_core::math::Aabb;
use brick_core::pack::{BrickGeometry, Connector, ConnectorKind};
use brick_core::rot::Axis;
use brick_core::units::STUD_RADIUS;
use brick_pack::format::POSITION_SCALE;
use std::collections::{BinaryHeap, HashMap, HashSet};

/// Two faces with a larger angle between them have a sharp edge.
const SHARP_ANGLE_DEGREES: f64 = 44.0;
/// How far a mesh can be from the LDraw shape, in LDU.
#[derive(Clone, Copy)]
pub struct Detail {
    /// For the full shape. With 0 it is exactly the LDraw shape.
    pub full: f64,
    /// For the simple shape. At the distance where it shows, this is approximately the
    /// size of a pixel.
    pub simple: f64,
}

impl Detail {
    /// For most bricks.
    pub const USUAL: Detail = Detail { full: 0.0, simple: 1.2 };
    /// For plants. They have thousands of small faces, and there are many in the world.
    pub const PLANT: Detail = Detail { full: 0.12, simple: 4.0 };
}

/// A point on the grid of the pack file. Equal points are exactly equal, so faces
/// that touch in LDraw also share their points here.
type Point = I64Vec3;
type Color = Option<[u8; 3]>;

/// A triangle in brick space, on the grid of the pack file.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Face {
    points: [Point; 3],
    /// `None` is the body color.
    color: Color,
}

fn to_grid(p: DVec3) -> Point {
    (p * f64::from(POSITION_SCALE)).round().as_i64vec3()
}

fn to_ldu(p: Point) -> DVec3 {
    p.as_dvec3() / f64::from(POSITION_SCALE)
}

impl Face {
    fn corners(&self) -> [DVec3; 3] {
        self.points.map(to_ldu)
    }

    /// The normal. Its length is two times the area.
    fn normal(&self) -> DVec3 {
        let [a, b, c] = self.corners();
        (b - a).cross(c - a)
    }
}

/// The full shape and the simple shape. The simple shape has no studs and no hollow
/// underside, so it needs the collision boxes and the connectors to close its holes.
pub fn build(
    shape: &Shape,
    colors: &HashMap<u32, [u8; 3]>,
    collision: &[Aabb],
    connectors: &[Connector],
    detail: Detail,
) -> Result<[BrickGeometry; 2], String> {
    let edges: HashSet<(Point, Point)> = shape
        .edges
        .iter()
        .map(|edge| edge.map(|p| to_grid(to_brick_space(p))))
        .map(|[a, b]| ordered(a, b))
        .collect();
    let faces = |keep: fn(Role) -> bool| -> Result<Vec<Face>, String> {
        let mut seen = HashSet::new();
        let mut faces = Vec::new();
        for triangle in shape.triangles.iter().filter(|t| keep(t.role)) {
            let points = triangle.points.map(|p| to_grid(to_brick_space(p)));
            let face = Face { points, color: color(triangle.color, colors)? };
            if face.normal().length() > 1e-6 && seen.insert(face) {
                faces.push(face);
            }
        }
        Ok(faces)
    };
    let mut full = faces(|_| true)?;
    if detail.full > 0.0 {
        full = simplify(full, detail.full);
    }
    let full = geometry(&full, &edges);
    let mut simple = faces(|role| role != Role::Stud)?;
    let holes = connectors.iter().filter(|c| c.kind == ConnectorKind::Stud);
    let lids: Vec<Face> = holes.flat_map(|stud| lid(stud, &simple)).collect();
    simple.extend(lids);
    close_underside(&mut simple, collision, connectors);
    let simple = simplify(visible(simple), detail.simple);
    // The corners of the simple shape are not the corners of the LDraw edges.
    Ok([full, geometry(&simple, &HashSet::new())])
}

fn color(code: u32, colors: &HashMap<u32, [u8; 3]>) -> Result<Color, String> {
    match code {
        BODY_COLOR => Ok(None),
        // A direct color: 0x2RRGGBB.
        0x200_0000..=0x2FF_FFFF => Ok(Some(rgb(code))),
        _ => match colors.get(&code) {
            Some(color) => Ok(Some(*color)),
            None => Err(format!("the color {code} is not in LDConfig.ldr")),
        },
    }
}

fn ordered(a: Point, b: Point) -> (Point, Point) {
    if a.to_array() <= b.to_array() { (a, b) } else { (b, a) }
}

/// Makes a mesh with smooth normals on round faces and sharp edges on the others.
/// `sharp` has the edge lines of the LDraw file.
fn geometry(faces: &[Face], sharp: &HashSet<(Point, Point)>) -> BrickGeometry {
    let normals: Vec<DVec3> = faces.iter().map(|face| face.normal().normalize()).collect();
    let mut at_point: HashMap<Point, Vec<usize>> = HashMap::new();
    for (i, face) in faces.iter().enumerate() {
        for point in face.points {
            at_point.entry(point).or_default().push(i);
        }
    }
    let limit = SHARP_ANGLE_DEGREES.to_radians().cos();
    // Two faces at a point are smooth together if they share an edge that is not sharp.
    let smooth = |a: usize, b: usize, point: Point| {
        normals[a].dot(normals[b]) > limit
            && faces[a].points.iter().any(|&other| {
                other != point
                    && faces[b].points.contains(&other)
                    && !sharp.contains(&ordered(point, other))
            })
    };
    // The angle of a face at a point is its part of the normal there.
    let angle = |i: usize, point: Point| {
        let points = faces[i].points;
        let k = points.iter().position(|p| *p == point).unwrap_or(0);
        let from = to_ldu(point);
        (to_ldu(points[(k + 1) % 3]) - from).angle_between(to_ldu(points[(k + 2) % 3]) - from)
    };

    let mut mesh = BrickGeometry::default();
    let mut vertices: HashMap<(Point, [i8; 3], Color), u32> = HashMap::new();
    for (i, face) in faces.iter().enumerate() {
        for point in face.points {
            // All faces that this face reaches around the point over smooth edges.
            let around = &at_point[&point];
            let mut group = vec![i];
            let mut next = 0;
            while next < group.len() {
                let from = group[next];
                next += 1;
                for &to in around {
                    if !group.contains(&to) && smooth(from, to, point) {
                        group.push(to);
                    }
                }
            }
            let sum: DVec3 = group.iter().map(|&f| normals[f] * angle(f, point)).sum();
            let mut normal = sum.normalize_or(normals[i]);
            if normal.dot(normals[i]) <= 0.1 {
                normal = normals[i];
            }
            let key = (point, (normal * 127.0).round().to_array().map(|v| v as i8), face.color);
            let index = *vertices.entry(key).or_insert_with(|| {
                mesh.positions.extend(to_ldu(point).as_vec3().to_array());
                mesh.normals.extend(normal.as_vec3().to_array());
                mesh.tints.extend(match face.color {
                    None => [0; 4],
                    Some([r, g, b]) => [r, g, b, 255],
                });
                mesh.vertex_count() as u32 - 1
            });
            mesh.indices.push(index);
        }
    }
    mesh
}

/// The faces that you see from outside.
fn visible(faces: Vec<Face>) -> Vec<Face> {
    const SIZE: usize = 400;
    let corners: Vec<[DVec3; 3]> = faces.iter().map(Face::corners).collect();
    let mut visible = vec![false; faces.len()];
    let views = [(0.0_f64, 8), (30.0, 8), (60.0, 4), (90.0, 1), (-30.0, 8), (-60.0, 4), (-90.0, 1)];
    for (elevation, count) in views {
        for i in 0..count {
            // Not along a main axis, where the walls of a brick are only lines.
            let azimuth = (f64::from(i) / f64::from(count) * 360.0 + 11.0).to_radians();
            let view = View::around(&corners, azimuth, elevation.to_radians(), SIZE);
            for pixel in rasterize(&corners, &view).iter().flatten() {
                visible[pixel.triangle] = true;
            }
        }
    }
    // A print can have parts that are smaller than a pixel.
    let keep = |(face, seen): (Face, bool)| (seen || face.color.is_some()).then_some(face);
    faces.into_iter().zip(visible).filter_map(keep).collect()
}

/// A disc at the base of a stud, if the body has a hole there.
fn lid(stud: &Connector, body: &[Face]) -> Vec<Face> {
    const SIDES: u32 = 16;
    let (center, up) = (stud.pos.as_dvec3(), stud.dir.vector().as_dvec3());
    // Not exactly the center, where corners of faces can meet.
    let across = up.any_orthonormal_vector();
    let test = center + across * 0.31 + up.cross(across) * 0.17;
    let is_closed = body.iter().any(|face| {
        let [a, b, c] = face.corners();
        let inside = |p: DVec3, q: DVec3| (q - p).cross(test - p).dot(up) >= 0.0;
        face.normal().normalize().dot(up) > 0.99
            && (a - center).dot(up).abs() < 0.1
            && inside(a, b)
            && inside(b, c)
            && inside(c, a)
    });
    if is_closed {
        return Vec::new();
    }
    let ring = (0..SIDES).map(|i| {
        let (sin, cos) = (f64::from(i) / f64::from(SIDES) * std::f64::consts::TAU).sin_cos();
        center + (across * cos + up.cross(across) * sin) * f64::from(STUD_RADIUS)
    });
    fan(&ring.collect::<Vec<_>>())
}

/// A convex polygon as faces with the body color.
fn fan(corners: &[DVec3]) -> Vec<Face> {
    let points: Vec<Point> = corners.iter().map(|p| to_grid(*p)).collect();
    let face = |i: usize| Face { points: [points[0], points[i], points[i + 1]], color: None };
    (1..points.len().saturating_sub(1)).map(face).collect()
}

/// Closes the hollow underside with one flat face at the level of the lowest sockets.
fn close_underside(body: &mut Vec<Face>, collision: &[Aabb], connectors: &[Connector]) {
    let below = connectors.iter().filter(|c| c.kind == ConnectorKind::Socket && c.dir == Axis::NY);
    let Some(level) = below.map(|c| f64::from(c.pos.y)).reduce(f64::min) else { return };
    let boxes: Vec<&Aabb> = collision.iter().filter(|b| (b.min.y - level).abs() < 0.5).collect();
    let points = body.iter().flat_map(Face::corners).filter(|p| (p.y - level).abs() < 0.1);
    let hull = convex_hull(points.map(|p| DVec2::new(p.x, p.z)).collect());

    // The outline is exact if the underside is convex. For a corner brick or an arch, it
    // is larger than the underside, and the boxes are better.
    let area: f64 = (0..hull.len()).map(|i| hull[i].perp_dot(hull[(i + 1) % hull.len()])).sum();
    let corners = || boxes.iter().flat_map(|b| [b.min.as_ivec3(), b.max.as_ivec3()]);
    let Some(min) = corners().reduce(IVec3::min) else { return };
    let Some(max) = corners().reduce(IVec3::max) else { return };
    let cells = (min.x..max.x).flat_map(|x| (min.z..max.z).map(move |z| (x, z)));
    let covered = cells.filter(|&(x, z)| {
        let point = DVec3::new(f64::from(x) + 0.5, level + 0.6, f64::from(z) + 0.5);
        boxes.iter().any(|b| b.contains(point))
    });
    let at = |p: &DVec2| DVec3::new(p.x, level, p.y);
    let is_convex = area / 2.0 < covered.count() as f64 * 1.1;
    let quad = |b: &&Aabb| {
        let (min, max) = (b.min, b.max);
        let corners = [(min.x, min.z), (max.x, min.z), (max.x, max.z), (min.x, max.z)];
        // The boxes of a round brick have corners that are outside of its shape.
        let inside = clip(corners.map(|(x, z)| DVec2::new(x, z)).to_vec(), &hull);
        fan(&inside.iter().map(at).collect::<Vec<_>>())
    };
    let lid: Vec<Face> = if is_convex {
        fan(&hull.iter().map(at).collect::<Vec<_>>())
    } else {
        boxes.iter().flat_map(quad).collect()
    };
    // The lower ends of the walls and tubes are in the plane of the new face.
    body.retain(|face| face.corners().iter().any(|p| (p.y - level).abs() > 0.1));
    body.extend(lid.into_iter().filter(|face| face.normal().length() > 1e-6));
}

/// The part of a polygon that is inside a convex polygon.
fn clip(mut polygon: Vec<DVec2>, convex: &[DVec2]) -> Vec<DVec2> {
    for (i, &a) in convex.iter().enumerate() {
        let edge = convex[(i + 1) % convex.len()] - a;
        let side = |p: DVec2| edge.perp_dot(p - a);
        let mut inside = Vec::new();
        for (k, &p) in polygon.iter().enumerate() {
            let next = polygon[(k + 1) % polygon.len()];
            if side(p) >= 0.0 {
                inside.push(p);
            }
            if side(p) * side(next) < 0.0 {
                inside.push(p.lerp(next, side(p) / (side(p) - side(next))));
            }
        }
        polygon = inside;
    }
    polygon
}

/// The corners of the smallest convex polygon around the points. In the (x, z) plane, the
/// polygon looks down (-Y).
fn convex_hull(mut points: Vec<DVec2>) -> Vec<DVec2> {
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    points.dedup();
    let mut hull: Vec<DVec2> = Vec::new();
    // First the lower side from left to right, then the upper side back.
    for back in [false, true] {
        let start = hull.len();
        let count = points.len();
        for i in 0..count {
            let point = points[if back { count - 1 - i } else { i }];
            while hull.len() >= start + 2 {
                let (a, b) = (hull[hull.len() - 2], hull[hull.len() - 1]);
                if (b - a).perp_dot(point - a) > 1e-9 {
                    break;
                }
                hull.pop();
            }
            hull.push(point);
        }
        // The last point is the first point of the other side.
        hull.pop();
    }
    hull
}

/// The boxes as a mesh, for the preview of the collision shape.
pub fn of_boxes(boxes: &[Aabb]) -> BrickGeometry {
    let mut faces = Vec::new();
    for b in boxes {
        for axis in 0..3 {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            for (side, turned) in [(b.max, false), (b.min, true)] {
                let corner = |p: DVec3, q: DVec3| {
                    let mut point = side;
                    (point[u], point[v]) = (p[u], q[v]);
                    to_grid(point)
                };
                let (p, q) = (corner(b.min, b.min), corner(b.max, b.max));
                let (r, s) = (corner(b.max, b.min), corner(b.min, b.max));
                let (r, s) = if turned { (s, r) } else { (r, s) };
                faces.extend([[p, r, q], [p, q, s]].map(|points| Face { points, color: None }));
            }
        }
    }
    geometry(&faces, &HashSet::new())
}

/// The sum of the squared distances to some planes (Garland and Heckbert, 1997).
#[derive(Clone, Copy, Default)]
struct Quadric([f64; 10]);

impl Quadric {
    fn plane(normal: DVec3, point: DVec3) -> Self {
        let (a, b, c, d) = (normal.x, normal.y, normal.z, -normal.dot(point));
        Self([a * a, a * b, a * c, a * d, b * b, b * c, b * d, c * c, c * d, d * d])
    }

    fn add(&mut self, other: &Self) {
        for (a, b) in self.0.iter_mut().zip(other.0) {
            *a += b;
        }
    }

    fn error(&self, p: DVec3) -> f64 {
        let q = &self.0;
        let squares = q[0] * p.x * p.x + q[4] * p.y * p.y + q[7] * p.z * p.z + q[9];
        let mixed = q[1] * p.x * p.y + q[2] * p.x * p.z + q[5] * p.y * p.z;
        squares + 2.0 * (mixed + q[3] * p.x + q[6] * p.y + q[8] * p.z)
    }
}

/// One possible step: the points `from` and `to` become the point `at`.
struct Step {
    error: f64,
    from: Point,
    to: Point,
    at: Point,
    /// The step is old if one of the points changed after it.
    ages: (u32, u32),
}

impl PartialEq for Step {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}
impl Eq for Step {}
impl PartialOrd for Step {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Step {
    /// The step with the smallest error is the largest, so a heap gives it first. The
    /// points make the order, and thus the pack, the same in each run.
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        let points = |s: &Self| (s.from.to_array(), s.to.to_array());
        other.error.total_cmp(&self.error).then_with(|| points(other).cmp(&points(self)))
    }
}

/// Removes edges until each more step would move the surface by more than `limit`.
fn simplify(faces: Vec<Face>, limit: f64) -> Vec<Face> {
    let mut faces: Vec<Option<Face>> = faces.into_iter().map(Some).collect();
    let mut at_point: HashMap<Point, Vec<usize>> = HashMap::new();
    let mut quadrics: HashMap<Point, Quadric> = HashMap::new();
    let mut borders: HashMap<(Point, Point), (usize, u32, HashSet<Color>)> = HashMap::new();
    for (i, face) in faces.iter().enumerate() {
        let face = face.expect("no face is removed yet");
        let quadric = Quadric::plane(face.normal().normalize(), to_ldu(face.points[0]));
        for k in 0..3 {
            let point = face.points[k];
            at_point.entry(point).or_default().push(i);
            quadrics.entry(point).or_default().add(&quadric);
            let edge = ordered(point, face.points[(k + 1) % 3]);
            let entry = borders.entry(edge).or_insert((i, 0, HashSet::new()));
            entry.1 += 1;
            entry.2.insert(face.color);
        }
    }
    // An outer border and a border between two colors must stay where they are: a plane
    // through the border, at a right angle to the face, holds them.
    let mut border_list: Vec<_> =
        borders.iter().filter(|(_, b)| b.1 == 1 || b.2.len() > 1).collect();
    border_list.sort_by_key(|((a, b), _)| (a.to_array(), b.to_array()));
    for ((a, b), (face, ..)) in border_list {
        let normal = faces[*face].expect("no face is removed yet").normal();
        let across = (to_ldu(*b) - to_ldu(*a)).cross(normal).normalize_or_zero();
        let quadric = Quadric::plane(across, to_ldu(*a));
        for point in [a, b] {
            quadrics.entry(*point).or_default().add(&quadric);
        }
    }

    let mut ages: HashMap<Point, u32> = HashMap::new();
    let mut heap = BinaryHeap::new();
    let step = |from: Point, to: Point, quadrics: &HashMap<_, Quadric>, ages: &HashMap<_, u32>| {
        let mut sum = quadrics[&from];
        sum.add(&quadrics[&to]);
        let choices = [from, to, (from + to) / 2];
        let error = |p: &Point| sum.error(to_ldu(*p)).max(0.0);
        let at = choices.into_iter().min_by(|a, b| error(a).total_cmp(&error(b))).unwrap_or(to);
        let age = |p| ages.get(p).copied().unwrap_or(0);
        Step { error: error(&at), from, to, at, ages: (age(&from), age(&to)) }
    };
    for (from, to) in borders.keys() {
        heap.push(step(*from, *to, &quadrics, &ages));
    }
    while let Some(Step { error, from, to, at, ages: old }) = heap.pop() {
        if error > limit * limit {
            break;
        }
        let age = |p| ages.get(p).copied().unwrap_or(0);
        if (age(&from), age(&to)) != old
            || !at_point.contains_key(&from)
            || !at_point.contains_key(&to)
        {
            continue;
        }
        // The faces around the two points, before and after the step.
        let mut around = [at_point[&from].clone(), at_point[&to].clone()].concat();
        around.sort_unstable();
        around.dedup();
        around.retain(|i| faces[*i].is_some());
        let moved = |face: Face| {
            let points = face.points.map(|p| if p == from || p == to { at } else { p });
            Face { points, ..face }
        };
        let flips = around.iter().any(|&i| {
            let before = faces[i].expect("it is there");
            let after = moved(before);
            let [a, b, c] = after.points;
            let gone = a == b || b == c || a == c;
            let (old, new) = (before.normal(), after.normal());
            !gone && new.dot(old) < 0.3 * new.length() * old.length() + 1e-9
        });
        // A point that other faces already use would join parts that do not touch.
        if flips || (at != from && at != to && at_point.contains_key(&at)) {
            continue;
        }
        let mut sum = quadrics[&from];
        sum.add(&quadrics[&to]);
        at_point.remove(&from);
        at_point.remove(&to);
        quadrics.insert(at, sum);
        for point in [from, to, at] {
            *ages.entry(point).or_default() += 1;
        }
        let mut neighbors: Vec<Point> = Vec::new();
        for i in around {
            let after = moved(faces[i].expect("it is there"));
            let [a, b, c] = after.points;
            if a == b || b == c || a == c {
                faces[i] = None;
                continue;
            }
            faces[i] = Some(after);
            at_point.entry(at).or_default().push(i);
            neighbors.extend(after.points.iter().filter(|p| **p != at));
        }
        neighbors.sort_by_key(|p| p.to_array());
        neighbors.dedup();
        for other in neighbors {
            heap.push(step(at, other, &quadrics, &ages));
        }
    }
    let mut seen = HashSet::new();
    let simple = faces.into_iter().flatten();
    simple.filter(|face| face.normal().length() > 1e-6 && seen.insert(*face)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ldraw::Triangle;

    /// A round wall with 16 sides, open at the top and at the bottom.
    fn ring(radius: f64, sides: u32) -> Shape {
        let at = |i: u32, y: f64| {
            let angle = f64::from(i % sides) / f64::from(sides) * std::f64::consts::TAU;
            DVec3::new(radius * angle.cos(), y, radius * angle.sin())
        };
        let mut shape = Shape::default();
        for i in 0..sides {
            let (a, b, c, d) = (at(i, 0.0), at(i + 1, 0.0), at(i + 1, 24.0), at(i, 24.0));
            for points in [[a, b, c], [a, c, d]] {
                shape.triangles.push(Triangle { points, color: BODY_COLOR, role: Role::Body });
            }
        }
        shape
    }

    fn faces(shape: &Shape) -> Vec<Face> {
        let face = |t: &Triangle| Face { points: t.points.map(to_grid), color: None };
        shape.triangles.iter().map(face).collect()
    }

    #[test]
    fn a_round_wall_is_smooth_and_an_edge_line_makes_it_sharp() {
        let round = faces(&ring(10.0, 16));
        let smooth = geometry(&round, &HashSet::new());
        assert_eq!(smooth.vertex_count(), 32, "neighbor faces share their vertices");
        let [a, _, _] = round[0].points;
        let above = to_grid(to_ldu(a) + DVec3::Y * 24.0);
        let sharp = geometry(&round, &HashSet::from([ordered(a, above)]));
        assert_eq!(sharp.vertex_count(), 34);
        let square = geometry(&faces(&ring(10.0, 4)), &HashSet::new());
        assert_eq!(square.vertex_count(), 16, "a corner of 90 degrees is sharp");
    }

    #[test]
    fn vis_07_the_simple_shape_is_smaller_and_near_the_full_shape() {
        let full = faces(&ring(10.0, 48));
        let simple = simplify(full.clone(), 1.2);
        assert!(simple.len() * 2 < full.len(), "{} of {}", simple.len(), full.len());
        for point in simple.iter().flat_map(Face::corners) {
            assert!((point.with_y(0.0).length() - 10.0).abs() < 1.3);
        }
    }

    #[test]
    fn vis_07_the_simple_shape_has_a_flat_underside_and_no_hole_below_a_stud() {
        let ring = ring(10.0, 16);
        let connector = |kind, y, dir| Connector { kind, pos: IVec3::new(0, y, 0), dir };
        let connectors = [
            connector(ConnectorKind::Stud, 0, Axis::PY),
            connector(ConnectorKind::Socket, -24, Axis::NY),
        ];
        let body = Aabb::from_ints(IVec3::new(-10, -24, -10), IVec3::new(10, 0, 10));
        let [_, simple] =
            build(&ring, &HashMap::new(), &[body], &connectors, Detail::USUAL).unwrap();
        let looks = |y: f32| simple.normals.chunks(3).any(|n| (n[1] - y).abs() < 0.01);
        assert!(looks(1.0) && looks(-1.0));
    }

    #[test]
    fn a_polygon_is_cut_at_a_convex_outline() {
        let points = |list: &[(f64, f64)]| list.iter().map(|p| DVec2::from(*p)).collect::<Vec<_>>();
        let square = points(&[(0., 0.), (4., 0.), (4., 4.), (0., 4.)]);
        let hull = convex_hull(points(&[(0., 0.), (4., 0.), (1., 1.), (0., 4.)]));
        assert_eq!(hull.len(), 3);
        assert_eq!(convex_hull(clip(square, &hull)), hull);
    }

    #[test]
    fn col_07_a_print_keeps_its_color_and_the_body_stays_open() {
        let colors = HashMap::from([(4, [180, 0, 0])]);
        assert_eq!(color(16, &colors), Ok(None));
        assert_eq!(color(4, &colors), Ok(Some([180, 0, 0])));
        assert_eq!(color(0x2FF_8000, &colors), Ok(Some([255, 128, 0])));
        assert!(color(999, &colors).is_err());
    }
}
