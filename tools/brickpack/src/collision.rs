//! Makes the collision boxes of a brick from its shape.
//!
//! 1. A grid of cells covers the body. Faces of the shape stop a flood that starts
//!    outside. What the flood does not reach is solid.
//! 2. The hollow underside counts as solid, because a brick below brings only studs
//!    into it. So does each other hollow that has a socket at its opening.
//! 3. Studs are not solid.
//! 4. Large boxes fill the solid cells. If small cells need too many boxes, larger cells
//!    make the steps of a slope or a round shape coarser.

use crate::ldraw::{Role, Shape, to_brick_space};
use brick_core::glam::{DVec3, IVec3};
use brick_core::math::Aabb;
use brick_core::pack::{Connector, ConnectorKind};
use brick_core::rot::Axis;
use brick_core::units::{HALF_STUD, PLATE, STUD_HEIGHT, STUD_RADIUS};
use brick_pack::format::POSITION_SCALE;

/// The width of the smallest cells in LDU.
const FINE: i32 = 2;
/// How many of the smallest cells are in a larger cell on each axis, and how many boxes
/// are permitted before the next line applies.
const LEVELS: [(i32, usize); 3] = [(1, 12), (2, 48), (4, 48)];

/// The distance of the point of a cell from its center.
const OFF_CENTER: DVec3 = DVec3::new(0.0137, 0.0071, 0.0103);

/// A grid of cells in brick space.
#[derive(Clone)]
struct Cells {
    /// The smallest corner of the grid in LDU.
    origin: IVec3,
    width: i32,
    size: IVec3,
    solid: Vec<bool>,
}

impl Cells {
    fn index(&self, c: IVec3) -> Option<usize> {
        let inside = c.cmpge(IVec3::ZERO).all() && c.cmplt(self.size).all();
        inside.then(|| (c.x + self.size.x * (c.y + self.size.y * c.z)) as usize)
    }

    fn is_solid(&self, c: IVec3) -> bool {
        self.index(c).is_some_and(|i| self.solid[i])
    }

    fn all(size: IVec3) -> impl Iterator<Item = IVec3> {
        (0..size.z).flat_map(move |z| {
            (0..size.y).flat_map(move |y| (0..size.x).map(move |x| IVec3::new(x, y, z)))
        })
    }

    /// The point that stands for a cell. It is a little off the center, because many
    /// LDraw faces and edges go exactly through the centers.
    fn center(&self, c: IVec3) -> DVec3 {
        let half = f64::from(self.width) / 2.0;
        (self.origin + c * self.width).as_dvec3() + half + OFF_CENTER
    }
}

/// The box around the body, without studs, on the grid of the meshes.
pub fn body_bounds(shape: &Shape) -> Option<Aabb> {
    let body = shape.triangles.iter().filter(|t| t.role != Role::Stud);
    let bounds = Aabb::of_points(body.flat_map(|t| t.points).map(to_brick_space))?;
    let scale = f64::from(POSITION_SCALE);
    let on_grid = |p: DVec3| (p * scale).round() / scale;
    Some(Aabb::new(on_grid(bounds.min), on_grid(bounds.max)))
}

/// The collision boxes of a brick.
pub fn boxes(shape: &Shape, connectors: &[Connector]) -> Vec<Aabb> {
    let Some(body) = body_bounds(shape) else { return Vec::new() };
    let fine = solid_cells(shape, &body, connectors);
    let mut boxes = Vec::new();
    for (factor, limit) in LEVELS {
        let mut cells = coarse(&fine, factor);
        free_studs(&mut cells, connectors);
        boxes = fill(&cells, limit + 1);
        if boxes.len() <= limit {
            break;
        }
    }
    let clip = |b: Aabb| Aabb::new(b.min.max(body.min), b.max.min(body.max));
    boxes.into_iter().map(clip).filter(Aabb::is_valid).collect()
}

/// The six directions, as the axis and the sign.
const DIRECTIONS: [Axis; 6] = Axis::ALL;

fn solid_cells(shape: &Shape, body: &Aabb, connectors: &[Connector]) -> Cells {
    let step = f64::from(FINE);
    // One empty cell around the body, where the flood starts.
    let origin = ((body.min / step + 0.01).floor() * step).as_ivec3() - FINE;
    let end = ((body.max / step - 0.01).ceil() * step).as_ivec3() + FINE;
    let size = (end - origin) / FINE;
    let count = (size.x * size.y * size.z) as usize;
    let mut cells = Cells { origin, width: FINE, size, solid: vec![false; count] };

    // `walls[axis][cell]`: how many faces are between this cell and the next one on
    // the axis. A very thin wall can be there with both of its faces.
    let mut walls: [Vec<Vec<f32>>; 3] = std::array::from_fn(|_| vec![Vec::new(); count]);
    // With the studs: without them, the body would have a hole below a hollow stud.
    for triangle in &shape.triangles {
        let points = triangle.points.map(to_brick_space);
        for (axis, walls) in walls.iter_mut().enumerate() {
            for (cell, at) in crossings(&cells, points, axis) {
                walls[cell].push(at);
            }
        }
    }

    // The flood from outside.
    let mut outside = vec![false; count];
    let mut open = vec![IVec3::ZERO];
    outside[0] = true;
    while let Some(cell) = open.pop() {
        for direction in DIRECTIONS {
            let next = cell + direction.vector();
            let Some(index) = cells.index(next) else { continue };
            if !outside[index] && walls_between(&cells, &walls, cell, direction).is_empty() {
                outside[index] = true;
                open.push(next);
            }
        }
    }
    for (solid, outside) in cells.solid.iter_mut().zip(&outside) {
        *solid = !outside;
    }
    // A wall that is thinner than a cell has no cell center in it.
    for (axis, walls) in walls.iter().enumerate() {
        for cell in Cells::all(size) {
            let Some(index) = cells.index(cell) else { continue };
            let list = &walls[index];
            let low = list.iter().copied().fold(f32::INFINITY, f32::min);
            let high = list.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            if high - low > 0.2 {
                let mut thin = cell;
                if (low + high) / 2.0 > cells.center(cell)[axis] as f32 + FINE as f32 / 2.0 {
                    thin[axis] += 1;
                }
                if let Some(i) = cells.index(thin) {
                    cells.solid[i] = true;
                }
            }
        }
    }

    let hollows = hollows(&cells, connectors);
    for cell in hollows {
        cells.solid[cell] = true;
    }
    remove_studs(&mut cells, connectors);
    cells
}

/// Where the line from cell center to cell center along `axis` goes through the
/// triangle: the cell before the triangle, and the position.
fn crossings(cells: &Cells, points: [DVec3; 3], axis: usize) -> Vec<(usize, f32)> {
    let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
    let [a, b, c] = points;
    let side = |a: DVec3, b: DVec3, p: DVec3| {
        (b[u] - a[u]) * (p[v] - a[v]) - (b[v] - a[v]) * (p[u] - a[u])
    };
    let area = side(a, b, c);
    if area.abs() < 1e-9 {
        return Vec::new();
    }
    let min = a.min(b).min(c);
    let max = a.max(b).max(c);
    let width = f64::from(cells.width);
    // The number of the cell whose point is at this value, with fractions.
    let first = cells.center(IVec3::ZERO);
    let number = |axis: usize, value: f64| (value - first[axis]) / width;
    let range = |axis: usize| {
        let last = cells.size[axis] - 1;
        (number(axis, min[axis]).floor() as i32).max(0)
            ..=(number(axis, max[axis]).ceil() as i32).min(last)
    };
    let mut found = Vec::new();
    for i in range(u) {
        for k in range(v) {
            let mut cell = IVec3::ZERO;
            (cell[u], cell[v]) = (i, k);
            let p = cells.center(cell);
            let weights = [side(b, c, p), side(c, a, p), side(a, b, p)].map(|w| w / area);
            if weights.iter().any(|w| *w < -1e-7) {
                continue;
            }
            let at = weights[0] * a[axis] + weights[1] * b[axis] + weights[2] * c[axis];
            cell[axis] = number(axis, at).floor() as i32;
            if let Some(index) = cells.index(cell) {
                found.push((index, at as f32));
            }
        }
    }
    found
}

fn walls_between<'a>(
    cells: &Cells,
    walls: &'a [Vec<Vec<f32>>; 3],
    cell: IVec3,
    direction: Axis,
) -> &'a [f32] {
    let step = direction.vector();
    let first = cell.min(cell + step);
    let axis = direction as usize / 2;
    cells.index(first).map_or(&[], |index| &walls[axis][index])
}

/// The empty cells of each hollow that receives studs: they are open only to one side,
/// and the brick has sockets there.
fn hollows(cells: &Cells, connectors: &[Connector]) -> Vec<usize> {
    // `closed[d][cell]`: a line from the cell in direction d meets something solid.
    let closed: Vec<Vec<bool>> = DIRECTIONS
        .iter()
        .map(|direction| {
            let mut closed = vec![false; cells.solid.len()];
            let mut order: Vec<IVec3> = Cells::all(cells.size).collect();
            order.sort_by_key(|cell| -cell.dot(direction.vector()));
            for cell in order {
                let next = cell + direction.vector();
                let (Some(i), Some(n)) = (cells.index(cell), cells.index(next)) else { continue };
                closed[i] = cells.solid[n] || closed[n];
            }
            closed
        })
        .collect();
    let opens_to =
        |side: Axis| connectors.iter().any(|c| c.kind == ConnectorKind::Socket && c.dir == side);
    // A hollow stud can have a hole that goes on into the brick.
    let below_stud = |side: Axis, point: DVec3| {
        connectors.iter().filter(|c| c.kind == ConnectorKind::Stud && c.dir == side).any(|stud| {
            let offset = point - stud.pos.as_dvec3();
            let along = side.vector().as_dvec3();
            let height = offset.dot(along);
            height < 0.0 && (offset - along * height).length() < f64::from(STUD_RADIUS)
        })
    };
    let is_hollow = |cell: &IVec3| {
        let index = cells.index(*cell).filter(|i| !cells.solid[*i])?;
        let open = DIRECTIONS.into_iter().filter(|side| !closed[*side as usize][index]);
        let (studs, others): (Vec<Axis>, Vec<Axis>) =
            open.partition(|side| below_stud(*side, cells.center(*cell)));
        let hollow = match others[..] {
            [] => !studs.is_empty(),
            [side] => opens_to(side),
            _ => false,
        };
        hollow.then_some(index)
    };
    Cells::all(cells.size).filter_map(|cell| is_hollow(&cell)).collect()
}

/// Makes the space of each stud empty.
fn remove_studs(cells: &mut Cells, connectors: &[Connector]) {
    for stud in connectors.iter().filter(|c| c.kind == ConnectorKind::Stud) {
        let along = stud.dir.vector().as_dvec3();
        for cell in Cells::all(cells.size) {
            let offset = cells.center(cell) - stud.pos.as_dvec3();
            let height = offset.dot(along);
            let radius = (offset - along * height).length();
            if (0.0..f64::from(STUD_HEIGHT)).contains(&height)
                && radius < f64::from(STUD_RADIUS) + 0.5
                && let Some(index) = cells.index(cell)
            {
                cells.solid[index] = false;
            }
        }
    }
}

/// Makes the space of a plate 1 x 1 on each stud empty. The leaves of a plant can go
/// around its stud, and the stud must still accept a brick.
fn free_studs(cells: &mut Cells, connectors: &[Connector]) {
    for stud in connectors.iter().filter(|c| c.kind == ConnectorKind::Stud) {
        let along = stud.dir.vector();
        let across = (IVec3::ONE - along.abs()) * HALF_STUD;
        let end = stud.pos + along * PLATE;
        let plate = Aabb::from_ints(stud.pos.min(end) - across, stud.pos.max(end) + across);
        for cell in Cells::all(cells.size) {
            let corner = cells.origin + cell * cells.width;
            if plate.overlaps(&Aabb::from_ints(corner, corner + cells.width))
                && let Some(index) = cells.index(cell)
            {
                cells.solid[index] = false;
            }
        }
    }
}

/// Cells that are `factor` times larger. One is solid if half of it is solid.
fn coarse(fine: &Cells, factor: i32) -> Cells {
    // The first fine cell is the empty border.
    let size = (fine.size - 2 + factor - 1) / factor;
    let origin = fine.origin + FINE;
    let count = |cell: IVec3| {
        let parts = Cells::all(IVec3::splat(factor));
        parts.filter(|part| fine.is_solid(cell * factor + part + 1)).count()
    };
    let half = (factor.pow(3) as usize).div_ceil(2);
    let solid = Cells::all(size).map(|cell| count(cell) >= half).collect();
    Cells { origin, width: fine.width * factor, size, solid }
}

/// Fills the solid cells with boxes, the largest box first, and stops at `limit`.
fn fill(cells: &Cells, limit: usize) -> Vec<Aabb> {
    // `sums[c]`: the number of solid cells below and including c - 1, on all axes.
    let size = cells.size + 1;
    let at = |c: IVec3| (c.x + size.x * (c.y + size.y * c.z)) as usize;
    let mut sums = vec![0i32; (size.x * size.y * size.z) as usize];
    for c in Cells::all(cells.size) {
        let n = c + 1;
        let (x, y, z) = (IVec3::X, IVec3::Y, IVec3::Z);
        sums[at(n)] =
            i32::from(cells.is_solid(c)) + sums[at(n - x)] + sums[at(n - y)] + sums[at(n - z)]
                - sums[at(n - x - y)]
                - sums[at(n - x - z)]
                - sums[at(n - y - z)]
                + sums[at(n - 1)];
    }
    let solid_in = |a: IVec3, b: IVec3| {
        let corner = |x: i32, y: i32, z: i32| sums[at(IVec3::new(x, y, z))];
        corner(b.x, b.y, b.z)
            - corner(a.x, b.y, b.z)
            - corner(b.x, a.y, b.z)
            - corner(b.x, b.y, a.z)
            + corner(a.x, a.y, b.z)
            + corner(a.x, b.y, a.z)
            + corner(b.x, a.y, a.z)
            - corner(a.x, a.y, a.z)
    };
    let is_full = |a: IVec3, b: IVec3| solid_in(a, b) == (b - a).element_product();
    const ORDERS: [[usize; 3]; 6] =
        [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]];

    // The largest box from each possible corner. Boxes can share cells.
    let mut candidates: Vec<(IVec3, IVec3)> = Vec::new();
    for start in Cells::all(cells.size).filter(|c| cells.is_solid(*c)) {
        // Only a corner of the solid: with a solid cell before it, a box is larger.
        for order in ORDERS {
            let mut min = start;
            let mut max = start + 1;
            for axis in order {
                while max[axis] < cells.size[axis] {
                    let mut next = max;
                    next[axis] += 1;
                    if !is_full(min, next) {
                        break;
                    }
                    max = next;
                }
                while min[axis] > 0 {
                    let mut next = min;
                    next[axis] -= 1;
                    if !is_full(next, max) {
                        break;
                    }
                    min = next;
                }
            }
            candidates.push((min, max));
        }
    }
    let key = |(a, b): &(IVec3, IVec3)| (a.to_array(), b.to_array());
    candidates.sort_by_key(key);
    candidates.dedup();

    let mut covered = vec![false; cells.solid.len()];
    let mut boxes = Vec::new();
    while boxes.len() < limit {
        let new_cells = |(min, max): &(IVec3, IVec3)| {
            let parts = Cells::all(*max - *min);
            parts.filter(|part| cells.index(*min + part).is_some_and(|i| !covered[i])).count()
        };
        candidates.retain(|candidate| new_cells(candidate) > 0);
        let Some((min, max)) = candidates.iter().max_by_key(|c| new_cells(c)).copied() else {
            break;
        };
        for part in Cells::all(max - min) {
            if let Some(index) = cells.index(min + part) {
                covered[index] = true;
            }
        }
        let corner = |c: IVec3| cells.origin + c * cells.width;
        boxes.push(Aabb::from_ints(corner(min), corner(max)));
    }
    boxes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ldraw::{BODY_COLOR, Triangle};

    /// The surface of a box, in LDraw space. `inside` turns it into a hollow.
    fn cuboid(min: [f64; 3], max: [f64; 3], role: Role) -> Vec<Triangle> {
        let (min, max) = (DVec3::from(min), DVec3::from(max));
        let mut triangles = Vec::new();
        for axis in 0..3 {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            for side in [min, max] {
                let corner = |a: f64, b: f64| {
                    let mut p = side;
                    (p[u], p[v]) = (a, b);
                    p
                };
                let (a, b) = (corner(min[u], min[v]), corner(max[u], min[v]));
                let (c, d) = (corner(max[u], max[v]), corner(min[u], max[v]));
                for points in [[a, b, c], [a, c, d]] {
                    triangles.push(Triangle { points, color: BODY_COLOR, role });
                }
            }
        }
        triangles
    }

    fn connector(kind: ConnectorKind, pos: [i32; 3], dir: Axis) -> Connector {
        Connector { kind, pos: IVec3::from(pos), dir }
    }

    #[test]
    fn a_hollow_brick_is_one_box_without_its_stud() {
        // A brick 1 x 1 with an open underside, as LDraw makes it.
        let mut triangles = cuboid([-10.0, 0.0, -10.0], [10.0, 24.0, 10.0], Role::Body);
        triangles.extend(cuboid([-6.0, 4.0, -6.0], [6.0, 24.0, 6.0], Role::Body));
        // The underside has no face where the hollow is.
        triangles.retain(|t| !t.points.iter().all(|p| p.y == 24.0));
        for (min, max) in [([-10.0, -10.0], [10.0, -6.0]), ([-10.0, 6.0], [10.0, 10.0])] {
            triangles.extend(cuboid([min[0], 20.0, min[1]], [max[0], 24.0, max[1]], Role::Body));
            triangles.extend(cuboid([min[1], 20.0, min[0]], [max[1], 24.0, max[0]], Role::Body));
        }
        triangles.extend(cuboid([-6.0, -4.0, -6.0], [6.0, 0.0, 6.0], Role::Stud));
        let shape = Shape { triangles, ..Shape::default() };
        let socket = connector(ConnectorKind::Socket, [0, -24, 0], Axis::NY);
        let stud = connector(ConnectorKind::Stud, [0, 0, 0], Axis::PY);
        let body = Aabb::from_ints(IVec3::new(-10, -24, -10), IVec3::new(10, 0, 10));
        assert_eq!(boxes(&shape, &[stud, socket]), [body]);
        // Without a socket the hollow stays open.
        assert!(boxes(&shape, &[stud]).len() > 1);
    }

    #[test]
    fn an_l_shape_is_two_boxes() {
        let mut triangles = cuboid([0.0, 0.0, 0.0], [40.0, 8.0, 20.0], Role::Body);
        triangles.extend(cuboid([0.0, 8.0, 0.0], [20.0, 24.0, 20.0], Role::Body));
        let boxes = boxes(&Shape { triangles, ..Shape::default() }, &[]);
        assert_eq!(boxes.len(), 2);
        let volume: f64 = boxes.iter().map(|b| (b.max - b.min).element_product()).sum();
        assert!(volume >= 40.0 * 8.0 * 20.0 + 20.0 * 16.0 * 20.0);
    }

    #[test]
    fn a_slope_gets_a_small_number_of_steps() {
        let (a, b, c) = (DVec3::ZERO, DVec3::new(80.0, 48.0, 0.0), DVec3::new(0.0, 48.0, 0.0));
        let up = DVec3::Z * 40.0;
        let quad = |a: DVec3, b: DVec3| [[a, b, b + up], [a, b + up, a + up]];
        let mut faces = vec![[a, b, c], [a + up, b + up, c + up]];
        faces.extend([quad(a, b), quad(b, c), quad(c, a)].concat());
        let triangle = |points| Triangle { points, color: BODY_COLOR, role: Role::Body };
        let triangles = faces.into_iter().map(triangle).collect();
        let boxes = boxes(&Shape { triangles, ..Shape::default() }, &[]);
        assert!((6..=14).contains(&boxes.len()), "{}", boxes.len());
    }
}
