//! Small geometry types that the contracts share. Vectors come from [`glam`].

use glam::{DVec3, IVec3};

/// Axis-aligned box in LDU. `min` is inside the box and `max` is its open end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb {
    /// The corner with the smallest coordinates.
    pub min: DVec3,
    /// The corner with the largest coordinates.
    pub max: DVec3,
}

impl Aabb {
    /// A box from two corners.
    pub const fn new(min: DVec3, max: DVec3) -> Self {
        Self { min, max }
    }

    /// A box with integer corners.
    pub fn from_ints(min: IVec3, max: IVec3) -> Self {
        Self { min: min.as_dvec3(), max: max.as_dvec3() }
    }

    /// The smallest box that contains all the points. `None` for no points.
    pub fn of_points(points: impl IntoIterator<Item = DVec3>) -> Option<Self> {
        let mut points = points.into_iter();
        let first = points.next()?;
        Some(points.fold(Self::new(first, first), |b, p| Self::new(b.min.min(p), b.max.max(p))))
    }

    /// True when the two boxes share a volume. Boxes that only touch do not overlap.
    pub fn overlaps(&self, other: &Aabb) -> bool {
        self.min.cmplt(other.max).all() && other.min.cmplt(self.max).all()
    }

    /// True when the point is in the box or on its border.
    pub fn contains(&self, p: DVec3) -> bool {
        p.cmpge(self.min).all() && p.cmple(self.max).all()
    }

    /// True when `inner` is in this box. `slack` permits a small error.
    pub fn contains_box(&self, inner: &Aabb, slack: f64) -> bool {
        inner.min.cmpge(self.min - slack).all() && inner.max.cmple(self.max + slack).all()
    }

    /// True when `min` is smaller than `max` on each axis and all values are finite.
    pub fn is_valid(&self) -> bool {
        self.min.is_finite() && self.max.is_finite() && self.min.cmplt(self.max).all()
    }

    /// The box moved by `offset`.
    pub fn translated(&self, offset: DVec3) -> Self {
        Self::new(self.min + offset, self.max + offset)
    }
}

/// A ray. `dir` has length 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ray {
    /// The start point.
    pub origin: DVec3,
    /// The direction, with length 1.
    pub dir: DVec3,
}

impl Ray {
    /// The point at `distance` along the ray.
    pub fn at(&self, distance: f64) -> DVec3 {
        self.origin + self.dir * distance
    }
}
