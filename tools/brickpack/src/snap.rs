//! Connection data of the LDCad Shadow Library.
//!
//! The library describes a stud and a hole as a cylinder (`SNAP_CYL`) with a gender
//! and a list of sections. The cylinder starts at its position and goes along the -Y
//! axis of its orientation. The game needs only what a stud can connect to, so all
//! other line types (clips, fingers, generic shapes) are left out. The language is at
//! <https://www.melkert.net/LDCad/tech/meta>.

use crate::ldraw::{Pose, pose, to_brick_space};
use brick_core::glam::{DMat3, DVec3};
use brick_core::math::Aabb;
use brick_core::pack::{Connector, ConnectorKind};
use brick_core::rot::Axis;
use brick_core::units::{STUD_HEIGHT, STUD_RADIUS, TUBE_RADIUS};

/// One line of a shadow file.
#[derive(Clone, Debug)]
pub enum SnapLine {
    /// Removes inherited data: all, or what has this id.
    Clear { id: Option<String> },
    /// A cylinder, one time at each pose of the grid.
    Cylinder { snap: Snap, grid: Vec<Pose> },
    /// The lines of a different shadow file, one time at each pose of the grid.
    Include { name: String, pose: Pose, grid: Vec<Pose> },
}

/// A section of a cylinder: `R 6 4` is round with radius 6 and length 4. `S` is a
/// square hole and `A` a hole for an axle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Section {
    shape: char,
    radius: f64,
    length: f64,
}

/// A cylinder that connects.
#[derive(Clone, Debug)]
pub struct Snap {
    pub id: Option<String>,
    male: bool,
    /// The two ends are open. A blind hole and a usual stud have one end.
    open: bool,
    sections: Vec<Section>,
    pose: Pose,
    /// A reference that makes a subfile longer can keep the data (`scale=YOnly`).
    scale_y: bool,
}

impl Snap {
    /// The snap in the space of the file that contains `at`. `None` if the reference
    /// changes the size, because the data is then not correct.
    pub fn placed(&self, at: &Pose) -> Option<Snap> {
        let scale = at.ori * self.pose.ori;
        let near_one = |axis: DVec3| (axis.length() - 1.0).abs() < 0.01;
        let sizes = near_one(scale.x_axis) && near_one(scale.z_axis);
        if !sizes || !(self.scale_y || near_one(scale.y_axis)) {
            return None;
        }
        Some(Snap { pose: at.then(&self.pose), ..self.clone() })
    }
}

/// Reads the connection lines of a shadow file.
pub fn parse(text: &str) -> Result<Vec<SnapLine>, String> {
    let mut lines = Vec::new();
    for line in text.lines() {
        let Some(meta) = line.trim().strip_prefix("0 !LDCAD ") else { continue };
        let (name, options) = meta.split_once(char::is_whitespace).unwrap_or((meta, ""));
        let option = |key: &str| {
            let options = options.split('[').filter_map(|o| o.split(']').next()?.split_once('='));
            let mut options = options.filter(|(k, _)| k.trim().eq_ignore_ascii_case(key));
            options.next().map(|(_, value)| value.trim().to_string())
        };
        // A group connects only to its own kind, for example the parts of a crane.
        if option("group").is_some() {
            continue;
        }
        let wrong = || format!("this shadow line is not correct: {line}");
        let id = option("id");
        let at = parse_pose(option("pos"), option("ori")).ok_or_else(wrong)?;
        let grid = match option("grid") {
            Some(grid) => parse_grid(&grid).ok_or_else(wrong)?,
            None => vec![Pose::IDENTITY],
        };
        // The grid has the orientation of the cylinder and starts at its position.
        let grid: Vec<Pose> = grid.iter().map(|cell| at.then(cell)).collect();
        match name {
            "SNAP_CLEAR" => lines.push(SnapLine::Clear { id }),
            "SNAP_INCL" => {
                let name = option("ref").ok_or_else(wrong)?;
                lines.push(SnapLine::Include { name, pose: Pose::IDENTITY, grid });
            }
            "SNAP_CYL" => {
                let mut sections = parse_sections(&option("secs").ok_or_else(wrong)?);
                if sections.is_empty() {
                    return Err(wrong());
                }
                let caps = option("caps").unwrap_or("one".into()).to_lowercase();
                let mut pose = Pose::IDENTITY;
                if option("center").is_some_and(|value| value == "true") {
                    let length: f64 = sections.iter().map(|section| section.length).sum();
                    pose.pos.y = length / 2.0;
                }
                let male = option("gender").is_none_or(|gender| gender.eq_ignore_ascii_case("M"));
                // "A" closes the start and "B" the end. A hole that opens at its end
                // is the same as a hole from the other side.
                if !male && caps == "a" {
                    let length: f64 = sections.iter().map(|section| section.length).sum();
                    pose.pos.y -= length;
                    pose.ori = DMat3::from_diagonal(DVec3::new(1.0, -1.0, -1.0));
                    sections.reverse();
                }
                let snap = Snap {
                    id,
                    male,
                    open: caps == "none",
                    sections,
                    pose,
                    scale_y: option("scale").is_some_and(|s| s == "YOnly" || s == "YandR"),
                };
                lines.push(SnapLine::Cylinder { snap, grid });
            }
            _ => {}
        }
    }
    Ok(lines)
}

fn numbers(text: &str) -> Option<Vec<f64>> {
    text.split_whitespace().map(|word| word.parse().ok()).collect()
}

fn parse_pose(pos: Option<String>, ori: Option<String>) -> Option<Pose> {
    let mut values = numbers(&pos.unwrap_or("0 0 0".into()))?;
    values.extend(numbers(&ori.unwrap_or("1 0 0 0 1 0 0 0 1".into()))?);
    Some(pose(values.as_slice().try_into().ok()?))
}

/// `R 6 4   S 6 12`. A flexible section such as `_L` belongs to a clip.
fn parse_sections(text: &str) -> Vec<Section> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let sections = words.as_chunks::<3>().0.iter().filter_map(|w| {
        let shape = w[0].chars().find(|c| c.is_alphabetic()).filter(|_| w[0].len() == 1);
        Some(Section {
            shape: shape.unwrap_or('L'),
            radius: w[1].parse().ok()?,
            length: w[2].parse().ok()?,
        })
    });
    sections.collect()
}

/// `C 4 C 2 20 20`: 4 columns along X and 2 along Z with a distance of 20. `C` puts
/// the columns around the position, without it they start there.
fn parse_grid(text: &str) -> Option<Vec<Pose>> {
    let mut words = text.split_whitespace().peekable();
    let mut axis = || {
        let centered = words.next_if(|word| word.eq_ignore_ascii_case("C")).is_some();
        words.next()?.parse::<u32>().ok().map(|count| (count, centered))
    };
    let (x, z) = (axis()?, axis()?);
    let step: Vec<f64> = words.map(|word| word.parse().ok()).collect::<Option<_>>()?;
    let [step_x, step_z] = step[..] else { return None };
    let place = |(count, centered): (u32, bool), step: f64, i: u32| {
        let start = if centered { f64::from(count - 1) / -2.0 } else { 0.0 };
        (start + f64::from(i)) * step
    };
    let mut grid = Vec::new();
    for i in 0..x.0 {
        for k in 0..z.0 {
            let pos = DVec3::new(place(x, step_x, i), 0.0, place(z, step_z, k));
            grid.push(Pose { pos, ori: DMat3::IDENTITY });
        }
    }
    Some(grid)
}

/// The connectors of a part, from its connection data and from the open ends of its
/// underside tubes. `body` is the box around the part without its studs. The second value
/// has a text for each place that was left out.
pub fn connectors(
    snaps: &[Snap],
    tubes: &[(DVec3, DVec3)],
    body: &Aabb,
) -> (Vec<Connector>, Vec<String>) {
    let mut found = Vec::new();
    for snap in snaps {
        let length: f64 = snap.sections.iter().map(|section| section.length).sum();
        // The cylinder goes along its -Y axis.
        let along = (snap.pose.ori * DVec3::NEG_Y).normalize();
        let (start, end) = (snap.pose.pos, snap.pose.point(DVec3::NEG_Y * length));
        let (first, last) = (snap.sections[0], snap.sections[snap.sections.len() - 1]);
        let round = |section: Section, radius: i32| {
            section.shape == 'R' && section.radius == f64::from(radius)
        };
        if snap.male {
            // A stud: its last part is as thick as a stud, and the end goes into the
            // hole. `pos` is at the base. A cylinder with the same thickness and two open
            // ends is a bar and not a stud.
            let height = f64::from(STUD_HEIGHT);
            let bar = snap.open && snap.sections.len() == 1;
            if round(last, STUD_RADIUS) && last.length >= height && !bar {
                found.push((ConnectorKind::Stud, end - along * height, along));
            }
            // The outside of a tube: `pos` is at its open end, which looks down. The
            // other end is in the brick.
            let down = |dir: DVec3| to_brick_space(dir).y < -0.5;
            if round(first, TUBE_RADIUS) && snap.open && down(-along) {
                found.push((ConnectorKind::Tube, start, -along));
            }
            if round(last, TUBE_RADIUS) && down(along) {
                found.push((ConnectorKind::Tube, end, along));
            }
        } else {
            // A stud fits into a round and into a square hole, but not into a hole for
            // an axle.
            let hole = |s: Section| "RS".contains(s.shape) && s.radius == f64::from(STUD_RADIUS);
            if hole(first) {
                found.push((ConnectorKind::Socket, start, -along));
            }
            if snap.open && hole(last) {
                found.push((ConnectorKind::Socket, end, along));
            }
        }
    }
    for &(pos, dir) in tubes.iter().filter(|(_, dir)| to_brick_space(*dir).y < -0.5) {
        // The library has no data for the hole of a tube, because LDCad cannot see
        // that a stud there is in the way of others. The snap engine can.
        found.push((ConnectorKind::Tube, pos, dir));
        found.push((ConnectorKind::Socket, pos, dir));
    }

    let mut connectors: Vec<Connector> = Vec::new();
    let mut left_out = Vec::new();
    for (kind, pos, dir) in found {
        let (mut pos, dir) = (to_brick_space(pos), to_brick_space(dir));
        let axis = Axis::nearest(dir);
        // In the data, a hole through a part can be some LDU longer than the part. LDCad
        // lets a brick slide in it, but here the opening must be exactly at the surface.
        if kind != ConnectorKind::Stud {
            pos = pos.clamp(body.min, body.max);
        }
        let grid = pos.round();
        let on_axis = dir.dot(axis.vector().as_dvec3()) > 0.9999;
        if !on_axis || pos.distance(grid) > 0.05 {
            left_out.push(format!("{kind:?} at {pos} with the direction {dir}"));
            continue;
        }
        let connector = Connector { kind, pos: grid.as_ivec3(), dir: axis };
        if !connectors.contains(&connector) {
            connectors.push(connector);
        }
    }
    // A tube that ends above the underside cannot touch four studs.
    let sockets: Vec<Connector> =
        connectors.iter().filter(|c| c.kind == ConnectorKind::Socket).copied().collect();
    connectors.retain(|c| {
        let height = |at: &Connector| at.pos.dot(at.dir.vector());
        let outer = sockets.iter().filter(|s| s.dir == c.dir).map(height).max();
        c.kind != ConnectorKind::Tube || outer.is_none_or(|outer| height(c) >= outer)
    });
    let order = |c: &Connector| (c.kind as u8, c.dir as u8, -c.pos.y, c.pos.z, c.pos.x);
    connectors.sort_by_key(order);
    (connectors, left_out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use brick_core::glam::IVec3;

    const BODY: Aabb = Aabb::new(DVec3::new(-10.0, -24.0, -10.0), DVec3::new(10.0, 0.0, 10.0));

    /// The connectors of shadow lines, without a part around them.
    fn read(lines: &str) -> Vec<Connector> {
        let text: String = lines.lines().map(|l| format!("0 !LDCAD {}\n", l.trim())).collect();
        let mut snaps = Vec::new();
        for line in parse(&text).unwrap() {
            if let SnapLine::Cylinder { snap, grid } = line {
                snaps.extend(grid.iter().filter_map(|at| snap.placed(at)));
            }
        }
        connectors(&snaps, &[], &BODY).0
    }

    fn connector(kind: ConnectorKind, pos: [i32; 3], dir: Axis) -> Connector {
        Connector { kind, pos: IVec3::from(pos), dir }
    }

    #[test]
    fn cat_02_a_stud_points_up_and_a_grid_of_sockets_looks_down() {
        let stud = read("SNAP_CYL [gender=M] [caps=one] [secs=R 6 4]");
        assert_eq!(stud, [connector(ConnectorKind::Stud, [0, 0, 0], Axis::PY)]);
        let sockets =
            read("SNAP_CYL [gender=F] [caps=one] [secs=S 6 20] [pos=0 24 0] [grid=C 2 1 20 0]");
        let socket = |x| connector(ConnectorKind::Socket, [x, -24, 0], Axis::NY);
        assert_eq!(sockets, [socket(-10), socket(10)]);
    }

    #[test]
    fn cat_02_a_round_plate_has_a_stud_above_its_wide_part() {
        let found = read(
            "SNAP_CYL [gender=M] [caps=none] [secs=R 10 3   R 6 4] [slide=true] [pos=0 3 0]
             SNAP_CYL [gender=M] [caps=none] [secs=R 10 3   R 8 5] [ori=-1 0 0 0 -1 0 0 0 1]",
        );
        let stud = connector(ConnectorKind::Stud, [0, 0, 0], Axis::PY);
        let tube = connector(ConnectorKind::Tube, [0, -8, 0], Axis::NY);
        assert_eq!(found, [stud, tube]);
    }

    #[test]
    fn snp_03_the_open_hole_of_a_headlight_brick_has_a_socket_at_its_wide_end() {
        let hole = "SNAP_CYL [gender=F] [caps=none] [secs=R 4 8   S 6 12] [center=true] \
                    [slide=true] [pos=0 10 0] [ori=1 0 0 0 0 1 0 -1 0]";
        let found = read(hole);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].kind, found[0].pos.y), (ConnectorKind::Socket, -10));
        assert_eq!(found[0].pos.z.abs(), 10);
        assert_eq!(found[0].dir.vector().z, found[0].pos.z.signum());
    }

    #[test]
    fn snp_05_a_ring_of_radius_8_is_a_tube_and_an_axle_hole_is_no_socket() {
        let found = read(
            "SNAP_CYL [gender=M] [caps=none] [secs=R 8 5] [center=true] [pos=0 21.5 0]
             SNAP_CYL [gender=F] [caps=none] [secs=A 6 24] [pos=0 24 0]
             SNAP_CYL [group=mast] [gender=F] [caps=one] [secs=R 6 4] [pos=0 24 0]",
        );
        assert_eq!(found, [connector(ConnectorKind::Tube, [0, -24, 0], Axis::NY)]);
    }

    #[test]
    fn a_connector_off_the_grid_or_a_scaled_one_is_left_out() {
        let line = "0 !LDCAD SNAP_CYL [gender=M] [caps=one] [secs=R 6 4] [pos=0 0.5 0]";
        let SnapLine::Cylinder { snap, .. } = &parse(line).unwrap()[0] else { panic!() };
        let at = Pose { pos: DVec3::Y * 0.5, ori: DMat3::IDENTITY };
        let snap = snap.placed(&at).unwrap();
        let (found, left_out) = connectors(std::slice::from_ref(&snap), &[], &BODY);
        assert_eq!((found.len(), left_out.len()), (0, 1));
        let wide = Pose { pos: DVec3::ZERO, ori: DMat3::from_diagonal(DVec3::new(2.0, 1.0, 1.0)) };
        assert!(snap.placed(&wide).is_none());
    }
}
