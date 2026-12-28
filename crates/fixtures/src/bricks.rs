//! The fixture bricks: simple boxes and cylinders with correct connectors.

use brick_core::glam::{IVec3, Vec3};
use brick_core::math::Aabb;
use brick_core::pack::{BrickDef, BrickFamily, BrickGeometry, BrickPack, BrickSize};
use brick_core::pack::{Connector, ConnectorKind};
use brick_core::rot::Axis;
use brick_core::units::{BRICK, HALF_STUD, PLATE, STUD, STUD_HEIGHT, STUD_RADIUS};

/// The start of the id of each fixture brick.
pub const FIXTURE_PREFIX: &str = "fixture:";

/// Vertices with this tint have the body color of the brick.
const BODY: [u8; 4] = [0, 0, 0, 0];
/// Vertices with this tint are always white, as a print is (COL-07).
const PRINT: [u8; 4] = [255, 255, 255, 255];
/// The number of sides of a cylinder.
const SIDES: usize = 12;

/// What a fixture brick has on its top.
#[derive(Clone, Copy, PartialEq)]
enum Top {
    /// One stud on each cell.
    Studs,
    /// A smooth top with a band in a fixed color.
    Smooth,
    /// One stud in the center, between the cells.
    CenterStud,
}

/// The shape of the body.
#[derive(Clone, Copy, PartialEq)]
enum Body {
    Box,
    /// A cylinder with a tube below, for 1 x 1 only.
    Round,
    /// A box with one more stud on the +Z side, for 1 x 1 only.
    SideStud,
}

struct Spec {
    id: &'static str,
    name: &'static str,
    family: BrickFamily,
    /// Cells along X and Z, and the height in LDU.
    cells: (i32, i32),
    height: i32,
    top: Top,
    body: Body,
}

const SPECS: [Spec; 11] = [
    spec("brick-1x1", "Fixture Brick 1 x 1", BrickFamily::Brick, (1, 1), BRICK),
    spec("brick-1x2", "Fixture Brick 1 x 2", BrickFamily::Brick, (2, 1), BRICK),
    spec("brick-2x2", "Fixture Brick 2 x 2", BrickFamily::Brick, (2, 2), BRICK),
    spec("brick-2x4", "Fixture Brick 2 x 4", BrickFamily::Brick, (4, 2), BRICK),
    spec("plate-1x2", "Fixture Plate 1 x 2", BrickFamily::Plate, (2, 1), PLATE),
    spec("plate-2x2", "Fixture Plate 2 x 2", BrickFamily::Plate, (2, 2), PLATE),
    spec("plate-2x4", "Fixture Plate 2 x 4", BrickFamily::Plate, (4, 2), PLATE),
    Spec {
        top: Top::Smooth,
        ..spec("tile-1x2", "Fixture Tile 1 x 2 with Band", BrickFamily::PrintedTile, (2, 1), PLATE)
    },
    Spec {
        top: Top::CenterStud,
        ..spec("jumper-1x2", "Fixture Plate 1 x 2 with 1 Stud", BrickFamily::Jumper, (2, 1), PLATE)
    },
    Spec {
        body: Body::Round,
        ..spec("round-1x1", "Fixture Brick 1 x 1 Round", BrickFamily::Round, (1, 1), BRICK)
    },
    Spec {
        body: Body::SideStud,
        ..spec(
            "side-stud-1x1",
            "Fixture Brick 1 x 1 with Stud on Side",
            BrickFamily::SideStud,
            (1, 1),
            BRICK,
        )
    },
];

const fn spec(
    id: &'static str,
    name: &'static str,
    family: BrickFamily,
    cells: (i32, i32),
    height: i32,
) -> Spec {
    Spec { id, name, family, cells, height, top: Top::Studs, body: Body::Box }
}

/// A brick pack with the 11 fixture bricks. Each call makes a new pack.
pub fn fixture_pack() -> BrickPack {
    BrickPack::new(SPECS.iter().map(build).collect())
}

/// Where the side stud is: below the top by the same distance as on LDraw part 87087.
const SIDE_STUD: IVec3 = IVec3::new(0, -(BRICK - HALF_STUD), HALF_STUD);

fn build(spec: &Spec) -> BrickDef {
    let (nx, nz) = spec.cells;
    let half = IVec3::new(nx * HALF_STUD, 0, nz * HALF_STUD);
    // The LDraw origin is in the center of the top of the body.
    let body = Aabb::from_ints(-half - IVec3::Y * spec.height, half);
    // Cell centers, and the points between four cells.
    let centers = lattice(nx, nz, HALF_STUD);
    let between = lattice(nx - 1, nz - 1, HALF_STUD);

    let mut studs: Vec<(IVec3, Axis)> = match spec.top {
        Top::Studs => centers.iter().map(|&(x, z)| (IVec3::new(x, 0, z), Axis::PY)).collect(),
        Top::Smooth => Vec::new(),
        Top::CenterStud => vec![(IVec3::ZERO, Axis::PY)],
    };
    if spec.body == Body::SideStud {
        studs.push((SIDE_STUD, Axis::PZ));
    }

    let mut connectors: Vec<Connector> =
        studs.iter().map(|&(pos, dir)| Connector { kind: ConnectorKind::Stud, pos, dir }).collect();
    let below = |kind, (x, z): (i32, i32)| Connector {
        kind,
        pos: IVec3::new(x, -spec.height, z),
        dir: Axis::NY,
    };
    connectors.extend(centers.iter().map(|&at| below(ConnectorKind::Socket, at)));
    // An underside tube: its outside goes between four studs, its hole takes one stud.
    let tubes = if spec.body == Body::Round { centers.clone() } else { between };
    for at in tubes {
        connectors.push(below(ConnectorKind::Tube, at));
        if spec.body != Body::Round {
            connectors.push(below(ConnectorKind::Socket, at));
        }
    }

    let mut simple = Mesh::default();
    let (min, max) = (body.min.as_vec3().to_array(), body.max.as_vec3().to_array());
    match (spec.body, spec.top) {
        (Body::Round, _) => {
            let base = [0.0, min[1], 0.0];
            simple.cylinder(base, Axis::PY, HALF_STUD as f32, spec.height as f32, BODY);
            simple.disc(base, Axis::NY, HALF_STUD as f32, BODY);
        }
        (_, Top::Smooth) => {
            // Three boxes along X. The one in the middle is the band.
            let band = STUD as f32 / 4.0;
            simple.cuboid(min, [-band, max[1], max[2]], BODY);
            simple.cuboid([-band, min[1], min[2]], [band, max[1], max[2]], PRINT);
            simple.cuboid([band, min[1], min[2]], max, BODY);
        }
        _ => simple.cuboid(min, max, BODY),
    }
    let mut full = Mesh(simple.0.clone());
    let mut bounds = body;
    for &(pos, dir) in &studs {
        let base = pos.as_vec3().to_array();
        full.cylinder(base, dir, STUD_RADIUS as f32, STUD_HEIGHT as f32, BODY);
        let top = pos + dir.vector() * STUD_HEIGHT;
        let radius = (IVec3::ONE - dir.vector().abs()) * STUD_RADIUS;
        bounds.min = bounds.min.min((pos - radius).as_dvec3());
        bounds.max = bounds.max.max((top + radius).as_dvec3());
    }

    BrickDef {
        id: format!("{FIXTURE_PREFIX}{}", spec.id),
        name: spec.name.to_string(),
        family: spec.family,
        size: BrickSize {
            width: nx as f32,
            depth: nz as f32,
            height: spec.height as f32 / PLATE as f32,
        },
        bounds,
        collision: vec![body],
        connectors,
        lods: [full.0, simple.0],
        thumbnail: None,
    }
}

/// The points of a grid of `nx` by `nz` points with a distance of one stud, around 0.
fn lattice(nx: i32, nz: i32, half: i32) -> Vec<(i32, i32)> {
    let at = |i: i32, n: i32| (2 * i - (n - 1)) * half;
    (0..nz).flat_map(|k| (0..nx).map(move |i| (at(i, nx), at(k, nz)))).collect()
}

/// Builds triangle meshes. All faces have their front on the outside.
#[derive(Default)]
struct Mesh(BrickGeometry);

impl Mesh {
    fn vertex(&mut self, position: [f32; 3], normal: [f32; 3], tint: [u8; 4]) -> u32 {
        let index = self.0.vertex_count() as u32;
        self.0.positions.extend(position);
        self.0.normals.extend(normal);
        self.0.tints.extend(tint);
        index
    }

    fn cuboid(&mut self, min: [f32; 3], max: [f32; 3], tint: [u8; 4]) {
        for axis in 0..3 {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            for (side, sign) in [(max, 1.0), (min, -1.0)] {
                let mut normal = [0.0; 3];
                normal[axis] = sign;
                // Counterclockwise when you look at the +axis side.
                let corners =
                    [(min[u], min[v]), (max[u], min[v]), (max[u], max[v]), (min[u], max[v])];
                let first = self.0.vertex_count() as u32;
                for (a, b) in corners {
                    let mut position = [0.0; 3];
                    (position[axis], position[u], position[v]) = (side[axis], a, b);
                    self.vertex(position, normal, tint);
                }
                let order = if sign > 0.0 { [0, 1, 2, 0, 2, 3] } else { [0, 2, 1, 0, 3, 2] };
                self.0.indices.extend(order.map(|i| first + i));
            }
        }
    }

    /// A cylinder from `base` along `dir`, with a cap at its far end.
    fn cylinder(&mut self, base: [f32; 3], dir: Axis, radius: f32, height: f32, tint: [u8; 4]) {
        let ring = ring(dir, radius);
        let along = dir.vector().as_vec3() * height;
        let first = self.0.vertex_count() as u32;
        for offset in &ring {
            let normal = (*offset / radius).to_array();
            let low = Vec3::from(base) + *offset;
            self.vertex(low.to_array(), normal, tint);
            self.vertex((low + along).to_array(), normal, tint);
        }
        let n = SIDES as u32;
        for i in 0..n {
            let (a, b) = (first + 2 * i, first + 2 * ((i + 1) % n));
            self.0.indices.extend([a, b, b + 1, a, b + 1, a + 1]);
        }
        let top = (Vec3::from(base) + along).to_array();
        self.disc(top, dir, radius, tint);
    }

    /// A flat disc around `center` that looks along `dir`.
    fn disc(&mut self, center: [f32; 3], dir: Axis, radius: f32, tint: [u8; 4]) {
        let normal = dir.vector().as_vec3().to_array();
        let middle = self.vertex(center, normal, tint);
        for offset in ring(dir, radius) {
            let position = Vec3::from(center) + offset;
            self.vertex(position.to_array(), normal, tint);
        }
        let n = SIDES as u32;
        for i in 0..n {
            self.0.indices.extend([middle, middle + 1 + i, middle + 1 + (i + 1) % n]);
        }
    }
}

/// Points on a circle around `dir`, counterclockwise when you look against `dir`.
fn ring(dir: Axis, radius: f32) -> Vec<Vec3> {
    let d = dir.vector().as_vec3();
    let u = if d.y != 0.0 { Vec3::X } else { Vec3::Y };
    let v = d.cross(u);
    (0..SIDES)
        .map(|i| {
            let angle = i as f32 / SIDES as f32 * std::f32::consts::TAU;
            (u * angle.cos() + v * angle.sin()) * radius
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use brick_core::glam::DVec3;

    fn stud_points(def: &BrickDef) -> Vec<DVec3> {
        let studs = def.connectors.iter().filter(|c| c.kind == ConnectorKind::Stud);
        studs.map(|c| c.pos.as_dvec3()).collect()
    }

    fn count(def: &BrickDef, kind: ConnectorKind) -> usize {
        def.connectors.iter().filter(|c| c.kind == kind).count()
    }

    #[test]
    fn the_fixture_pack_obeys_the_pack_contract() {
        let pack = fixture_pack();
        assert_eq!(pack.validate(), Vec::<String>::new());
        assert_eq!(pack.bricks().len(), SPECS.len());
        assert!(pack.bricks().iter().all(|def| def.id.starts_with(FIXTURE_PREFIX)));
        assert!(pack.find("fixture:brick-2x4").is_some());
    }

    #[test]
    fn snp_05_a_2_x_4_brick_has_studs_sockets_and_tubes() {
        let pack = fixture_pack();
        let def = pack.brick(pack.find("fixture:brick-2x4").unwrap());
        assert_eq!(count(def, ConnectorKind::Stud), 8);
        assert_eq!(count(def, ConnectorKind::Tube), 3);
        assert_eq!(count(def, ConnectorKind::Socket), 8 + 3);
        assert_eq!((def.size.width, def.size.depth, def.size.height), (4.0, 2.0, 3.0));
        assert_eq!(def.bounds.max.y, STUD_HEIGHT as f64);
        // A brick that is one brick height higher puts each socket on a stud.
        let up = IVec3::Y * BRICK;
        for stud in def.connectors.iter().filter(|c| c.kind == ConnectorKind::Stud) {
            assert!(def.connectors.iter().any(|c| {
                c.kind == ConnectorKind::Socket
                    && c.pos + up == stud.pos
                    && c.dir == stud.dir.opposite()
            }));
        }
    }

    #[test]
    fn the_special_fixtures_have_their_connectors() {
        let pack = fixture_pack();
        let get = |id: &str| pack.brick(pack.find(id).unwrap());
        let studs = |id: &str| stud_points(get(id));
        assert!(studs("fixture:tile-1x2").is_empty());
        assert_eq!(studs("fixture:jumper-1x2"), [DVec3::ZERO]);
        assert_eq!(count(get("fixture:round-1x1"), ConnectorKind::Tube), 1);
        let side = get("fixture:side-stud-1x1");
        assert!(side.connectors.iter().any(|c| c.dir == Axis::PZ && c.pos == SIDE_STUD));
        assert_eq!(side.bounds.max.z, (HALF_STUD + STUD_HEIGHT) as f64);
        // COL-07: only the tile has a fixed color.
        for def in pack.bricks() {
            let fixed = def.lods[0].tints.chunks(4).any(|tint| tint[3] == 255);
            assert_eq!(fixed, def.id == "fixture:tile-1x2", "{}", def.id);
        }
    }

    #[test]
    fn vis_07_the_simple_shape_has_no_studs_and_all_faces_look_out() {
        for def in fixture_pack().bricks() {
            assert!(def.lods[1].indices.len() <= def.lods[0].indices.len());
            for mesh in &def.lods {
                let point = |i: u32| Vec3::from_slice(&mesh.positions[i as usize * 3..][..3]);
                let normal = |i: u32| Vec3::from_slice(&mesh.normals[i as usize * 3..][..3]);
                for t in mesh.indices.chunks(3) {
                    let face = (point(t[1]) - point(t[0])).cross(point(t[2]) - point(t[0]));
                    assert!(face.length() > 0.0, "{}: empty triangle", def.id);
                    for &i in t {
                        assert!((normal(i).length() - 1.0).abs() < 1e-4);
                        assert!(face.dot(normal(i)) > 0.0, "{}: a face looks in", def.id);
                    }
                }
            }
        }
    }
}
