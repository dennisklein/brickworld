//! The 24 right-angle directions of a brick.
//!
//! A brick turns only in steps of 90 degrees (PRT-05, PRT-06), so its direction is one
//! of 24 rotations. A [`Rot`] is the index of that rotation. Save files store it, so
//! the numbering never changes:
//!
//! ```text
//! rot = 4 * up + yaw
//! ```
//!
//! `up` says where the local +Y axis of the brick points: 0 +Y, 1 -Y, 2 +X, 3 -X, 4 +Z,
//! 5 -Z. `yaw` is the number of quarter turns about the local +Y axis, done first.
//! Thus Rot 0 to 3 are the upright brick with a yaw of 0, 90, 180 and 270 degrees.
//!
//! All tables contain integers, so a rotation never adds a rounding error.

use glam::{DQuat, DVec3, IVec3};
use std::sync::OnceLock;

/// A signed main axis. Connectors use it for their direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Axis {
    /// +X
    PX = 0,
    /// -X
    NX = 1,
    /// +Y, up
    PY = 2,
    /// -Y, down
    NY = 3,
    /// +Z
    PZ = 4,
    /// -Z
    NZ = 5,
}

impl Axis {
    /// All six axes in the order of their numbers.
    pub const ALL: [Axis; 6] = [Axis::PX, Axis::NX, Axis::PY, Axis::NY, Axis::PZ, Axis::NZ];

    /// The axis with this number, 0 to 5.
    pub const fn from_index(index: u8) -> Option<Axis> {
        if index < 6 { Some(Self::ALL[index as usize]) } else { None }
    }

    /// The unit vector of the axis.
    pub const fn vector(self) -> IVec3 {
        match self {
            Axis::PX => IVec3::new(1, 0, 0),
            Axis::NX => IVec3::new(-1, 0, 0),
            Axis::PY => IVec3::new(0, 1, 0),
            Axis::NY => IVec3::new(0, -1, 0),
            Axis::PZ => IVec3::new(0, 0, 1),
            Axis::NZ => IVec3::new(0, 0, -1),
        }
    }

    /// The axis that points the other way.
    pub const fn opposite(self) -> Axis {
        Self::ALL[(self as usize) ^ 1]
    }

    /// The main axis nearest to `v`.
    pub fn nearest(v: DVec3) -> Axis {
        let a = v.abs();
        let i = if a.x >= a.y && a.x >= a.z {
            0
        } else if a.y >= a.z {
            1
        } else {
            2
        };
        Self::ALL[i * 2 + usize::from(v[i] < 0.0)]
    }
}

/// Row-major 3 x 3 matrix with the entries -1, 0 and 1.
pub type Mat3 = [[i32; 3]; 3];

const IDENTITY: Mat3 = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];
/// Quarter turns about the main axes, in the positive direction.
const QUARTER_X: Mat3 = [[1, 0, 0], [0, 0, -1], [0, 1, 0]];
const QUARTER_Y: Mat3 = [[0, 0, 1], [0, 1, 0], [-1, 0, 0]];
const QUARTER_Z: Mat3 = [[0, -1, 0], [1, 0, 0], [0, 0, 1]];

fn mul(a: &Mat3, b: &Mat3) -> Mat3 {
    let mut m = [[0; 3]; 3];
    for (r, row) in m.iter_mut().enumerate() {
        for (c, cell) in row.iter_mut().enumerate() {
            *cell = (0..3).map(|k| a[r][k] * b[k][c]).sum();
        }
    }
    m
}

fn power(m: &Mat3, quarter_turns: i32) -> Mat3 {
    (0..quarter_turns.rem_euclid(4)).fold(IDENTITY, |acc, _| mul(m, &acc))
}

struct Tables {
    matrices: [Mat3; 24],
    compose: [[u8; 24]; 24],
    inverse: [u8; 24],
}

fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| {
        // Base rotations that move local +Y to +Y, -Y, +X, -X, +Z and -Z.
        let bases = [
            IDENTITY,
            power(&QUARTER_X, 2),
            power(&QUARTER_Z, 3),
            QUARTER_Z,
            QUARTER_X,
            power(&QUARTER_X, 3),
        ];
        let mut matrices = [IDENTITY; 24];
        for (i, m) in matrices.iter_mut().enumerate() {
            *m = mul(&bases[i / 4], &power(&QUARTER_Y, (i % 4) as i32));
        }
        let find = |m: &Mat3| matrices.iter().position(|x| x == m).expect("closed group") as u8;
        let mut compose = [[0; 24]; 24];
        let mut inverse = [0; 24];
        for a in 0..24 {
            for b in 0..24 {
                compose[a][b] = find(&mul(&matrices[a], &matrices[b]));
                if compose[a][b] == 0 {
                    inverse[a] = b as u8;
                }
            }
        }
        Tables { matrices, compose, inverse }
    })
}

/// One of the 24 right-angle rotations. The default is "not turned".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rot(u8);

/// C-07: yaw, pitch and roll in degrees, each one 0, 90, 180 or 270.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RotAngles {
    /// Turn about +Y, done last.
    pub yaw: u16,
    /// Turn about +X.
    pub pitch: u16,
    /// Turn about +Z, done first.
    pub roll: u16,
}

impl Rot {
    /// The number of rotations.
    pub const COUNT: u8 = 24;
    /// Not turned.
    pub const IDENTITY: Rot = Rot(0);

    /// The rotation with this index. `None` if the index is 24 or more.
    pub const fn new(index: u8) -> Option<Rot> {
        if index < Self::COUNT { Some(Rot(index)) } else { None }
    }

    /// The index, 0 to 23.
    pub const fn index(self) -> u8 {
        self.0
    }

    /// All 24 rotations in the order of their indices.
    pub fn all() -> impl Iterator<Item = Rot> {
        (0..Self::COUNT).map(Rot)
    }

    /// The rotation matrix.
    pub fn matrix(self) -> Mat3 {
        tables().matrices[self.0 as usize]
    }

    /// The rotation with this matrix. `None` if the matrix is not one of the 24.
    pub fn from_matrix(m: &Mat3) -> Option<Rot> {
        tables().matrices.iter().position(|x| x == m).map(|i| Rot(i as u8))
    }

    /// Turns an integer vector.
    pub fn apply(self, v: IVec3) -> IVec3 {
        let m = self.matrix();
        IVec3::new(
            m[0][0] * v.x + m[0][1] * v.y + m[0][2] * v.z,
            m[1][0] * v.x + m[1][1] * v.y + m[1][2] * v.z,
            m[2][0] * v.x + m[2][1] * v.y + m[2][2] * v.z,
        )
    }

    /// Turns a vector with fractions. The result is exact for exact input.
    pub fn apply_f64(self, v: DVec3) -> DVec3 {
        let m = self.matrix();
        let row = |r: usize| m[r][0] as f64 * v.x + m[r][1] as f64 * v.y + m[r][2] as f64 * v.z;
        DVec3::new(row(0), row(1), row(2))
    }

    /// Where the axis points after the rotation.
    pub fn apply_axis(self, axis: Axis) -> Axis {
        Axis::nearest(self.apply(axis.vector()).as_dvec3())
    }

    /// The rotation that does `first` and then `self`.
    pub fn after(self, first: Rot) -> Rot {
        Rot(tables().compose[self.0 as usize][first.0 as usize])
    }

    /// The rotation that takes this one back.
    pub fn inverse(self) -> Rot {
        Rot(tables().inverse[self.0 as usize])
    }

    /// The rotation of `quarter_turns` times 90 degrees about a signed main axis.
    pub fn about(axis: Axis, quarter_turns: i32) -> Rot {
        let base = [QUARTER_X, QUARTER_Y, QUARTER_Z][axis as usize / 2];
        let turns = if axis as usize % 2 == 1 { -quarter_turns } else { quarter_turns };
        Self::from_matrix(&power(&base, turns)).expect("a quarter turn is one of the 24")
    }

    /// Turns a brick that has this direction about an axis of its frame.
    /// PRT-05 uses the axis +Y. PRT-06 uses the horizontal axis nearest to the view.
    pub fn turned(self, axis: Axis, quarter_turns: i32) -> Rot {
        Self::about(axis, quarter_turns).after(self)
    }

    /// The same rotation as a quaternion.
    pub fn quat(self) -> DQuat {
        let m = self.matrix();
        let col = |c: usize| DVec3::new(m[0][c] as f64, m[1][c] as f64, m[2][c] as f64);
        DQuat::from_mat3(&glam::DMat3::from_cols(col(0), col(1), col(2)))
    }

    /// C-07: yaw, pitch and roll for the panel. The result prefers a roll of 0 and
    /// then a pitch of 0, so the panel shows the simplest numbers.
    pub fn angles(self) -> RotAngles {
        for roll in 0..4 {
            for pitch in 0..4 {
                for yaw in 0..4 {
                    let m = mul(
                        &power(&QUARTER_Y, yaw),
                        &mul(&power(&QUARTER_X, pitch), &power(&QUARTER_Z, roll)),
                    );
                    if m == self.matrix() {
                        let deg = |turns: i32| turns as u16 * 90;
                        return RotAngles { yaw: deg(yaw), pitch: deg(pitch), roll: deg(roll) };
                    }
                }
            }
        }
        unreachable!("each rotation has yaw, pitch and roll")
    }
}

/// A point of a brick, given in brick space, in the frame of the brick.
pub fn brick_point_to_frame(pos: IVec3, rot: Rot, local: IVec3) -> IVec3 {
    pos + rot.apply(local)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn has_24_different_proper_rotations() {
        let set: HashSet<Mat3> = Rot::all().map(Rot::matrix).collect();
        assert_eq!(set.len(), 24);
        for rot in Rot::all() {
            let m = rot.matrix();
            let det = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
                - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
                + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
            assert_eq!(det, 1);
        }
    }

    /// If this test fails, old save files show their bricks in wrong directions.
    #[test]
    fn keeps_the_numbering_that_save_files_use() {
        let expected = [
            "100010001",
            "001010-100",
            "-10001000-1",
            "00-1010100",
            "1000-1000-1",
            "0010-10100",
            "-1000-10001",
            "00-10-10-100",
            "010-100001",
            "01000-1-100",
            "01010000-1",
            "010001100",
            "0-10100001",
            "0-10001-100",
            "0-10-10000-1",
            "0-1000-1100",
            "10000-1010",
            "001100010",
            "-100001010",
            "00-1-100010",
            "1000010-10",
            "001-1000-10",
            "-10000-10-10",
            "00-11000-10",
        ];
        for (rot, text) in Rot::all().zip(expected) {
            let flat: String = rot.matrix().iter().flatten().map(|v| v.to_string()).collect();
            assert_eq!(flat, text, "rot {}", rot.index());
        }
    }

    #[test]
    fn uses_rot_equal_to_4_times_up_plus_yaw() {
        let ups = [Axis::PY, Axis::NY, Axis::PX, Axis::NX, Axis::PZ, Axis::NZ];
        for rot in Rot::all() {
            assert_eq!(rot.apply_axis(Axis::PY), ups[rot.index() as usize / 4]);
        }
        // Yaw is counter-clockwise from above: +X goes to -Z.
        assert_eq!(Rot(1).apply(IVec3::X), IVec3::NEG_Z);
        assert_eq!(Rot::about(Axis::PY, 1), Rot(1));
        assert_eq!(Rot::about(Axis::PY, -1), Rot(3));
    }

    #[test]
    fn composes_and_inverts() {
        let v = IVec3::new(1, 2, 3);
        for a in Rot::all() {
            assert_eq!(a.after(a.inverse()), Rot::IDENTITY);
            assert_eq!(Rot::from_matrix(&a.matrix()), Some(a));
            for b in Rot::all() {
                assert_eq!(a.after(b).apply(v), a.apply(b.apply(v)));
            }
        }
    }

    #[test]
    fn turns_about_signed_axes() {
        assert_eq!(Rot::about(Axis::NX, 1), Rot::about(Axis::PX, -1));
        assert_eq!(Rot::about(Axis::PZ, 4), Rot::IDENTITY);
        for a in Rot::all() {
            let full = (0..4).fold(a, |rot, _| rot.turned(Axis::PX, 1));
            assert_eq!(full, a);
        }
        assert_eq!(Axis::PX.opposite(), Axis::NX);
        assert_eq!(Axis::nearest(DVec3::new(0.2, -0.1, -0.9)), Axis::NZ);
    }

    #[test]
    fn gives_quaternions_that_agree_with_the_matrices() {
        let v = DVec3::new(1.0, 2.0, 3.0);
        for rot in Rot::all() {
            assert!((rot.quat() * v).distance(rot.apply_f64(v)) < 1e-12);
        }
    }

    #[test]
    fn c_07_gives_yaw_pitch_and_roll_for_all_24_directions() {
        let set: HashSet<RotAngles> = Rot::all().map(Rot::angles).collect();
        assert_eq!(set.len(), 24);
        for yaw in 0..4u8 {
            assert_eq!(Rot(yaw).angles(), RotAngles { yaw: yaw as u16 * 90, pitch: 0, roll: 0 });
        }
    }

    #[test]
    fn moves_a_point_of_a_brick_into_its_frame() {
        let p = brick_point_to_frame(IVec3::new(100, 8, 40), Rot(1), IVec3::new(10, 0, 0));
        assert_eq!(p, IVec3::new(100, 8, 30));
    }
}
