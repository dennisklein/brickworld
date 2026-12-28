//! Examines the brick pack in `web/pack/`, which the page loads.

use brick_core::glam::{DVec3, Vec3};
use brick_core::math::Aabb;
use brick_core::pack::{BrickDef, BrickFamily, BrickPack, Connector, ConnectorKind};
use brick_core::rot::Axis;
use brick_core::units::{HALF_STUD, PLATE};
use brick_pack::format::{
    CONNECTIONS_FILE, GEOMETRY_FILE, PACK_FILE, THUMBNAILS_FILE, decode, family_name,
};
use std::collections::HashSet;
use std::path::PathBuf;

fn path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../web/pack").join(name)
}

fn pack() -> BrickPack {
    let [pack, connections, geometry] =
        [PACK_FILE, CONNECTIONS_FILE, GEOMETRY_FILE].map(|name| std::fs::read(path(name)).unwrap());
    decode(&pack, &connections, &geometry).unwrap()
}

fn find<'a>(pack: &'a BrickPack, id: &str) -> &'a BrickDef {
    pack.brick(pack.find(id).unwrap_or_else(|| panic!("no brick {id}")))
}

fn count(def: &BrickDef, kind: ConnectorKind) -> usize {
    def.connectors.iter().filter(|c| c.kind == kind).count()
}

#[test]
fn g_18_the_pack_has_80_bricks_in_the_order_of_the_families() {
    let pack = pack();
    let expected: Vec<&str> = BrickFamily::ALL
        .into_iter()
        .flat_map(|family| std::iter::repeat_n(family_name(family), family.catalog_count()))
        .collect();
    let families: Vec<&str> = pack.bricks().iter().map(|def| family_name(def.family)).collect();
    assert_eq!(families, expected);
}

#[test]
fn cat_04_bricks_have_their_ldraw_number_and_name() {
    let pack = pack();
    assert_eq!(find(&pack, "3001").name, "Brick 2 x 4");
    assert_eq!(find(&pack, "30385").name, "Rock 1 x 1 Crystal 5 Point");
    assert!(pack.bricks().iter().all(|def| !def.name.contains("  ") && !def.name.contains('~')));
}

#[test]
fn cat_02_a_2_x_4_brick_has_its_studs_sockets_and_tubes() {
    let pack = pack();
    let def = find(&pack, "3001");
    assert_eq!((def.size.width, def.size.depth, def.size.height), (4.0, 2.0, 3.0));
    assert_eq!(count(def, ConnectorKind::Stud), 8);
    assert_eq!(count(def, ConnectorKind::Tube), 3);
    // One for each stud below, and the hole of each tube.
    assert_eq!(count(def, ConnectorKind::Socket), 8 + 3);
    assert_eq!(def.collision, [Aabb::new(DVec3::new(-40., -24., -20.), DVec3::new(40., 0., 20.))]);
}

#[test]
fn snp_03_side_studs_point_to_the_side() {
    let pack = pack();
    let side = |id: &str| {
        let studs = find(&pack, id).connectors.iter().filter(|c| c.kind == ConnectorKind::Stud);
        studs.filter(|c| c.dir != Axis::PY).count()
    };
    assert_eq!(["4070", "87087", "47905", "4733", "11211"].map(side), [1, 1, 2, 4, 2]);
    // The hole in the back of the headlight brick takes a stud.
    let hole = |c: &Connector| c.kind == ConnectorKind::Socket && c.dir == Axis::NZ;
    assert!(find(&pack, "4070").connectors.iter().any(hole));
}

/// The space of a plate 1 x 1 that is on a connector.
fn plate_on(c: &Connector) -> Aabb {
    let (pos, along) = (c.pos.as_dvec3(), c.dir.vector().as_dvec3());
    let across = (DVec3::ONE - along.abs()) * f64::from(HALF_STUD);
    let end = pos + along * f64::from(PLATE);
    // A little smaller, as in the snap engine: bricks that touch do not collide.
    let inset = DVec3::splat(0.3);
    Aabb::new(pos.min(end) - across + inset, pos.max(end) + across - inset)
}

#[test]
fn snp_01_a_plate_fits_on_each_stud_and_below_each_socket() {
    for def in pack().bricks() {
        for c in def.connectors.iter().filter(|c| c.kind != ConnectorKind::Tube) {
            let plate = plate_on(c);
            let blocked = def.collision.iter().any(|b| b.overlaps(&plate));
            assert!(!blocked, "{}: the body is in the way at {c:?}", def.id);
        }
    }
}

#[test]
fn wld_04_scenery_stands_on_its_lowest_sockets() {
    for def in pack().bricks().iter().filter(|def| def.family == BrickFamily::Decorative) {
        let sockets = def.connectors.iter().filter(|c| c.kind == ConnectorKind::Socket);
        let ground = sockets.map(|c| f64::from(c.pos.y)).reduce(f64::min).unwrap();
        let lowest = def.collision.iter().map(|b| b.min.y).reduce(f64::min).unwrap();
        assert_eq!(lowest, ground, "{}", def.id);
    }
}

#[test]
fn col_07_only_printed_tiles_have_fixed_colors() {
    for def in pack().bricks() {
        for mesh in &def.lods {
            let print = mesh.tints.chunks(4).any(|tint| tint[3] == 255);
            assert_eq!(print, def.family == BrickFamily::PrintedTile, "{}", def.id);
        }
    }
}

#[test]
fn vis_07_the_simple_shape_is_much_smaller() {
    let pack = pack();
    let triangles =
        |lod: usize| pack.bricks().iter().map(|def| def.lods[lod].indices.len() / 3).sum::<usize>();
    assert!(triangles(1) * 5 < triangles(0), "{} of {}", triangles(1), triangles(0));
    assert_eq!(find(&pack, "3001").lods[1].indices.len() / 3, 12);
    // It is not wider than the full shape.
    for def in pack.bricks().iter().filter(|def| def.family == BrickFamily::Round) {
        let radius = |lod: usize| {
            let points = def.lods[lod].positions.chunks(3);
            points.map(|p| p[0].hypot(p[2])).fold(0.0, f32::max)
        };
        assert!(radius(1) < radius(0) + 1.3, "{}: {} {}", def.id, radius(1), radius(0));
    }
}

#[test]
fn the_front_of_each_face_agrees_with_its_normals() {
    for def in pack().bricks() {
        for mesh in &def.lods {
            let at = |list: &[f32], i: u32| Vec3::from_slice(&list[i as usize * 3..][..3]);
            for t in mesh.indices.chunks(3) {
                let [a, b, c] = [t[0], t[1], t[2]].map(|i| at(&mesh.positions, i));
                let face = (b - a).cross(c - a).normalize_or_zero();
                assert!(face != Vec3::ZERO, "{}: an empty face", def.id);
                for &i in t {
                    assert!(face.dot(at(&mesh.normals, i)) > 0.0, "{}: a wrong normal", def.id);
                }
            }
        }
    }
}

#[test]
fn cat_05_each_brick_has_its_own_image() {
    let pack = pack();
    let places: HashSet<_> =
        pack.bricks().iter().filter_map(|def| def.thumbnail).map(|t| (t.x, t.y)).collect();
    assert_eq!(places.len(), 80);
    let file = std::fs::read(path(THUMBNAILS_FILE)).unwrap();
    assert_eq!((&file[..4], &file[8..12]), (&b"RIFF"[..], &b"WEBP"[..]));
}

#[test]
fn b_02_the_pack_names_its_sources_and_licenses() {
    let pack = pack();
    let licenses: Vec<&str> = pack.credits.iter().map(|c| c.license.as_str()).collect();
    assert_eq!(licenses, ["CC BY 2.0", "CC BY-SA 4.0"]);
    assert!(pack.credits.iter().all(|c| !c.authors.is_empty() && !c.changes.is_empty()));
    let license = std::fs::read_to_string(path("LICENSE-connections.md")).unwrap();
    assert!(license.starts_with("Attribution-ShareAlike 4.0 International"));
}

#[test]
fn b_01_the_pack_is_small() {
    let files = [PACK_FILE, CONNECTIONS_FILE, GEOMETRY_FILE, THUMBNAILS_FILE];
    let bytes: u64 = files.iter().map(|name| path(name).metadata().unwrap().len()).sum();
    assert!(bytes < 2_000_000, "{bytes}");
}
