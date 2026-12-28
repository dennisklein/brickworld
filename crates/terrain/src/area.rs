//! The box of a drag (TER-04, TER-05, TER-08, G-11, G-12). No game data is necessary
//! here: a drag is a start cell, a surface, and the rays of the camera.

use brick_core::camera::CameraPose;
use brick_core::glam::{DVec3, IVec3};
use brick_core::math::Ray;
use brick_core::rot::Axis;
use brick_core::terrain::{CELL_SIZE, Cell, cell_box, cell_of_point};
use brick_core::units::{DRAG_BLOCK_LIMIT, STUD};
use brick_core::units::{TERRAIN_REACH_VERTICAL_PLATES, WORLD_HEIGHT_PLATES};
use std::f64::consts::FRAC_PI_2;

/// The view must turn by this angle, in radians, before a click becomes a drag. Far
/// away, a block is smaller than the usual movement of the hand during a click.
const CLICK_ANGLE: f64 = 0.006;
/// The camera must fly this far, in LDU, before a click becomes a drag.
const CLICK_DISTANCE: f64 = 0.5 * STUD as f64;
/// For the box height, the box is at least this far away, in LDU. So a small movement
/// of the mouse does not make a very high box near the camera.
const LIFT_DISTANCE_MIN: f64 = 8.0 * STUD as f64;
/// Above this pitch, in radians, the height grows linearly. See [`lift_curve`].
const LIFT_LINEAR_PITCH: f64 = 0.9;
/// A point that is farther away than each reach, in LDU.
const FAR: f64 = 1.0e5;

/// The cells that the Terrain tool can reach from a camera position (TER-03), from the
/// first cell to the second cell.
pub fn reachable(camera: DVec3, reach: f64) -> (Cell, Cell) {
    let at = cell_of_point(camera);
    let studs = (reach / f64::from(STUD)) as i32;
    let size = IVec3::new(studs, TERRAIN_REACH_VERTICAL_PLATES, studs);
    let (min, max) = (at - size, at + size);
    (min.with_y(min.y.max(0)), max.with_y(max.y.min(WORLD_HEIGHT_PLATES - 1)))
}

/// The box of a drag now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    /// The first cell.
    pub min: Cell,
    /// The last cell.
    pub max: Cell,
    /// G-11: the player wants a larger box than the limits permit.
    pub at_limit: bool,
}

impl Area {
    /// The number of cells along each axis.
    pub fn size(&self) -> IVec3 {
        self.max - self.min + IVec3::ONE
    }

    /// The number of cells.
    pub fn count(&self) -> usize {
        let size = self.size();
        size.x as usize * size.y as usize * size.z as usize
    }

    /// G-11: for example "20 × 14 × 3, 840 blocks": width, depth and height.
    pub fn label(&self) -> String {
        let (size, count) = (self.size(), self.count());
        let digits = count.to_string();
        let mut number = String::new();
        for (i, digit) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i).is_multiple_of(3) {
                number.push(',');
            }
            number.push(digit);
        }
        let blocks = if count == 1 { "block" } else { "blocks" };
        format!("{} × {} × {}, {number} {blocks}", size.x, size.z, size.y)
    }
}

/// While the player holds the key for the box height.
#[derive(Clone, Copy, Debug)]
struct Lift {
    /// The value of [`lift_curve`] and the depth when the player pushed the key.
    curve: f64,
    depth: f64,
    /// The distance from the camera to the moving corner of the box in LDU.
    distance: f64,
    /// The view (yaw, pitch) when the player pushed the key.
    view: (f64, f64),
}

/// A drag in progress.
#[derive(Clone, Copy, Debug)]
pub struct Drag {
    start: Cell,
    /// The direction out of the surface on which the drag started (G-12).
    out: Axis,
    /// The surface: its coordinate along `out`, in LDU.
    surface: f64,
    /// Where the click was, until the drag starts.
    click: Option<Ray>,
    /// The corner opposite to `start`, in the first layer.
    corner: Cell,
    /// Layers from the first one, out of the surface or into it.
    depth: i32,
    lift: Option<Lift>,
    /// How far the view turned (yaw, pitch) while the player set the height. The base
    /// does not use these turns. Without this, the box would jump to the new target
    /// when the key goes up, because the crosshair is then above the box.
    turned: (f64, f64),
    area: Area,
}

impl Drag {
    /// Starts at a cell. `out` points out of the surface, and `in_front` says that the
    /// cell is in front of the surface (a new block) and not behind it.
    pub fn new(start: Cell, out: Axis, in_front: bool, ray: Ray) -> Self {
        let axis = index_of(out);
        let bounds = cell_box(start);
        let upper = (out.vector()[axis] > 0) != in_front;
        Self {
            start,
            out,
            surface: if upper { bounds.max[axis] } else { bounds.min[axis] },
            click: Some(ray),
            corner: start,
            depth: 0,
            lift: None,
            turned: (0.0, 0.0),
            area: Area { min: start, max: start, at_limit: false },
        }
    }

    /// The box now.
    pub fn area(&self) -> Area {
        self.area
    }

    /// True after the first movement: the player does not only click.
    pub fn is_moving(&self) -> bool {
        self.click.is_none()
    }

    /// The camera moved, or the player pushed or released the key for the box height.
    /// `reach`: see [`reachable`].
    pub fn update(&mut self, camera: &CameraPose, set_height: bool, reach: (Cell, Cell)) {
        let ray = camera.aim_ray();
        if let Some(click) = self.click {
            let still = ray.dir.distance(click.dir) < CLICK_ANGLE
                && ray.origin.distance(click.origin) < CLICK_DISTANCE;
            if still && !set_height {
                return;
            }
            self.click = None;
        }
        let axis = index_of(self.out);
        if set_height {
            let lift = *self.lift.get_or_insert_with(|| {
                let corner = (self.corner * CELL_SIZE + CELL_SIZE / 2).as_dvec3();
                Lift {
                    curve: lift_curve(camera.pitch),
                    depth: self.depth.into(),
                    view: (camera.yaw - self.turned.0, camera.pitch - self.turned.1),
                    distance: (corner - camera.pos).with_y(0.0).length().max(LIFT_DISTANCE_MIN),
                }
            });
            // TER-08: up in the view is up on the ground, and out of a wall.
            let sign = if self.out == Axis::NY { -1.0 } else { 1.0 };
            let raised = lift.distance * (lift_curve(camera.pitch) - lift.curve) * sign;
            self.turned = (camera.yaw - lift.view.0, camera.pitch - lift.view.1);
            self.depth = (lift.depth + raised / f64::from(CELL_SIZE[axis])).round() as i32;
        } else {
            self.lift = None;
            let pitch = (camera.pitch - self.turned.1).clamp(-FRAC_PI_2, FRAC_PI_2);
            let base = CameraPose { yaw: camera.yaw - self.turned.0, pitch, ..*camera };
            self.corner = self.aim_at_surface(&base.aim_ray());
        }
        self.limit(set_height, reach);
    }

    /// The cell of the first layer that the ray points at.
    fn aim_at_surface(&self, ray: &Ray) -> Cell {
        let axis = index_of(self.out);
        let distance = (self.surface - ray.origin[axis]) / ray.dir[axis];
        // Above the horizon, the ray does not hit the surface: the player wants a box
        // that is as long as possible in this direction.
        let point = if distance.is_finite() && (0.0..FAR).contains(&distance) {
            ray.at(distance)
        } else {
            let mut along = ray.dir;
            along[axis] = 0.0;
            ray.origin + along.normalize_or_zero() * FAR
        };
        let mut cell = cell_of_point(point);
        cell[axis] = self.start[axis];
        cell
    }

    /// Makes the box from the corner and the depth, and keeps it in its limits.
    fn limit(&mut self, set_height: bool, (low, high): (Cell, Cell)) {
        let axis = index_of(self.out);
        let mut wanted = self.corner;
        wanted[axis] += self.depth * self.out.vector()[axis];
        // The start cell is always permitted, also after a flight away from it.
        let end = wanted.clamp(low.min(self.start), high.max(self.start));
        let mut size = (end - self.start).abs() + IVec3::ONE;
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        let limit = DRAG_BLOCK_LIMIT as i64;
        let layer = i64::from(size[u]) * i64::from(size[v]);
        if layer * i64::from(size[axis]) > limit {
            if set_height {
                size[axis] = (limit / layer).max(1) as i32;
            } else {
                // Keep the shape of the rectangle.
                let permitted = limit / i64::from(size[axis]);
                let scale = (permitted as f64 / layer as f64).sqrt();
                let small = ((f64::from(size[u]) * scale) as i64).max(1);
                let other = (permitted / small).min(size[v].into());
                size[u] = (permitted / other).min(size[u].into()) as i32;
                size[v] = other as i32;
            }
        }
        let end = self.start + (end - self.start).signum() * (size - IVec3::ONE);
        // The next movement of the mouse starts from the box that the player sees.
        self.corner = end;
        self.corner[axis] = self.start[axis];
        self.depth = (end[axis] - self.start[axis]) * self.out.vector()[axis];
        self.area =
            Area { min: self.start.min(end), max: self.start.max(end), at_limit: end != wanted };
    }
}

/// The number of the coordinate that an axis changes.
pub fn index_of(axis: Axis) -> usize {
    let vector = axis.vector();
    (0..3).find(|&i| vector[i] != 0).unwrap_or(1)
}

/// How high a point is at the distance 1 when the camera looks at it with this pitch.
/// It is the tangent, so on the ground the box follows the crosshair. Near the vertical
/// direction the tangent has no limit, so the curve continues there as a line.
fn lift_curve(pitch: f64) -> f64 {
    let limited = pitch.clamp(-LIFT_LINEAR_PITCH, LIFT_LINEAR_PITCH);
    let tangent = LIFT_LINEAR_PITCH.tan();
    limited.tan() + (pitch - limited) * (1.0 + tangent * tangent)
}

#[cfg(test)]
mod tests {
    use super::*;

    const EVERYWHERE: (Cell, Cell) = (IVec3::new(-9999, 0, -9999), IVec3::new(9999, 383, 9999));

    /// A camera at 12 plates above the plane y = 800 that looks along -Z.
    fn camera(pitch: f64) -> CameraPose {
        CameraPose { pos: DVec3::new(10.0, 896.0, 10.0), yaw: 0.0, pitch }
    }

    fn drag_on_ground(pitch: f64) -> Drag {
        let start = IVec3::new(0, 100, -5);
        Drag::new(start, Axis::PY, true, camera(pitch).aim_ray())
    }

    #[test]
    fn ter_10_g_11_a_box_stops_at_80_000_blocks_and_keeps_its_shape() {
        let mut drag = drag_on_ground(-1.0);
        // One layer to the limits of the reach is not larger than the limit.
        drag.update(&camera(-0.001), false, reachable(camera(0.0).pos, 2800.0));
        assert!(drag.area().at_limit);
        assert_eq!(drag.area().min.z, -140);
        // 40 layers.
        drag.depth = 39;
        let look = CameraPose { yaw: 0.8, ..camera(-0.02) };
        drag.update(&look, false, EVERYWHERE);
        let area = drag.area();
        assert!(area.at_limit);
        assert!((78_000..=DRAG_BLOCK_LIMIT).contains(&area.count()), "{}", area.count());
        let size = area.size();
        assert_eq!(size.y, 40);
        assert!((f64::from(size.x) / f64::from(size.z) - 1.0).abs() < 0.15, "{size}");
        // The height stops also.
        drag.update(&look, true, EVERYWHERE);
        drag.update(&CameraPose { pitch: 1.5, ..look }, true, EVERYWHERE);
        assert!(drag.area().at_limit && drag.area().count() <= DRAG_BLOCK_LIMIT);
    }

    #[test]
    fn g_11_the_label_gives_the_size_and_the_number_of_blocks() {
        let area = |x, y, z| Area {
            min: IVec3::ZERO,
            max: IVec3::new(x - 1, y - 1, z - 1),
            at_limit: false,
        };
        assert_eq!(area(20, 3, 14).label(), "20 × 14 × 3, 840 blocks");
        assert_eq!(area(200, 2, 200).label(), "200 × 200 × 2, 80,000 blocks");
        assert_eq!(area(1, 1, 1).label(), "1 × 1 × 1, 1 block");
    }

    #[test]
    fn a_click_with_a_small_movement_of_the_hand_changes_one_block() {
        let mut drag = drag_on_ground(-0.1);
        drag.update(&camera(-0.104), false, EVERYWHERE);
        assert!(!drag.is_moving());
        assert_eq!(drag.area().count(), 1);
        drag.update(&camera(-0.12), false, EVERYWHERE);
        assert!(drag.is_moving());
        assert!(drag.area().count() > 1);
    }

    #[test]
    fn ter_03_the_box_ends_at_the_reach_above_the_horizon() {
        let mut drag = drag_on_ground(-1.0);
        let reach = reachable(camera(0.0).pos, 2800.0);
        assert_eq!(reach, (IVec3::new(-140, 0, -140), IVec3::new(140, 256, 140)));
        drag.update(&camera(0.5), false, reach);
        let area = drag.area();
        assert_eq!((area.min, area.max), (IVec3::new(0, 100, -140), IVec3::new(0, 100, -5)));
        assert!(area.at_limit);
        // After a flight away from the start, the start stays in the box.
        let away = CameraPose { pos: DVec3::new(10.0, 896.0, -9000.0), ..camera(0.5) };
        drag.update(&away, false, reachable(away.pos, 2800.0));
        assert_eq!(drag.area().max.z, -5);
    }

    #[test]
    fn g_12_a_drag_on_a_wall_makes_a_box_on_the_wall_and_shift_pulls_it_out() {
        // The wall is the plane z = -200, and its blocks are behind it.
        let start = IVec3::new(0, 112, -11);
        let mut drag = Drag::new(start, Axis::PZ, false, camera(0.0).aim_ray());
        let look = CameraPose { yaw: -0.3, ..camera(0.2) };
        drag.update(&look, false, EVERYWHERE);
        let area = drag.area();
        assert_eq!((area.min.z, area.max.z), (-11, -11));
        assert!(area.size().x > 2 && area.size().y > 4, "{}", area.size());
        let base = area.size();
        drag.update(&look, true, EVERYWHERE);
        drag.update(&CameraPose { pitch: 0.6, ..look }, true, EVERYWHERE);
        let out = drag.area();
        assert_eq!((out.min.z, out.size().with_z(1)), (-11, base));
        assert!(out.max.z > -11, "up is out of the wall");
        drag.update(&CameraPose { pitch: -0.3, ..look }, true, EVERYWHERE);
        assert!(drag.area().min.z < -11, "down is into the wall");
    }

    #[test]
    fn ter_08_the_box_does_not_jump_when_shift_goes_up() {
        let mut drag = drag_on_ground(-0.6);
        let view = |yaw, pitch| CameraPose { yaw, ..camera(pitch) };
        drag.update(&view(-0.2, -0.45), false, EVERYWHERE);
        let base = drag.area().size();
        // The view goes above the horizon, and the box becomes a tower.
        drag.update(&view(-0.2, -0.45), true, EVERYWHERE);
        drag.update(&view(-0.25, 0.4), true, EVERYWHERE);
        let tower = drag.area();
        assert!(tower.size().y > 10 && tower.size().with_y(1) == base, "{}", tower.size());
        drag.update(&view(-0.25, 0.4), false, EVERYWHERE);
        assert_eq!(drag.area(), tower);
        // The base changes again from its last size, and the height stays.
        drag.update(&view(-0.45, 0.4), false, EVERYWHERE);
        let wide = drag.area().size();
        assert!(wide.x > base.x && wide.x < base.x + 6 && wide.y == tower.size().y, "{wide}");
        // A second time.
        drag.update(&view(-0.45, 0.4), true, EVERYWHERE);
        drag.update(&view(-0.45, 0.3), true, EVERYWHERE);
        let lower = drag.area();
        assert!(lower.size().y < tower.size().y);
        drag.update(&view(-0.45, 0.3), false, EVERYWHERE);
        assert_eq!(drag.area(), lower);
    }

    #[test]
    fn ter_08_the_height_grows_evenly_with_the_pitch_in_all_directions() {
        for out in [Axis::PY, Axis::NY, Axis::PX] {
            let mut drag = drag_on_ground(-1.5);
            drag.out = out;
            drag.click = None;
            let mut last = None;
            for step in 0..=30 {
                let pitch = -FRAC_PI_2 + f64::from(step) * 0.1;
                drag.update(&camera(pitch), true, EVERYWHERE);
                let depth = drag.depth * if out == Axis::NY { -1 } else { 1 };
                assert!(last.is_none_or(|last| depth >= last && depth < last + 25), "{depth}");
                last = Some(depth);
            }
            assert!(last > Some(10));
        }
    }
}
