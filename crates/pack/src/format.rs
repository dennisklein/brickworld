//! The layout of the pack files in `web/pack/`.
//!
//! ```text
//! pack.json         PackJson: names, sizes, collision boxes, mesh sizes, credits
//! connections.json  ConnectionsJson: the connectors of each brick (CC BY-SA 4.0)
//! geometry.bin      the meshes, see below
//! thumbs.webp       the images for the brick picker; the browser reads this file
//! ```
//!
//! `geometry.bin` starts with [`GEOMETRY_MAGIC`]. Then come the meshes in the order of
//! `pack.json`: for each brick the full shape and then the simple shape. `pack.json`
//! has the number of vertices `v` and of indices `i` of each mesh. All numbers are
//! little-endian. One mesh is:
//!
//! ```text
//! 3 v   i16   positions in units of 1 / POSITION_SCALE LDU
//! 3 v   i8    normals, 127 is 1
//!   v   u8    tint: 0 is the body color, n is the color n - 1 of `colors` in pack.json
//!   i   u16   indices
//! ```
//!
//! `version` in `pack.json` is a checksum of the other two files. [`decode`] examines
//! it, so files of two different builds give an error and not a wrong brick.

use brick_core::glam::{DVec3, IVec3};
use brick_core::math::Aabb;
use brick_core::pack::{
    BrickDef, BrickFamily, BrickGeometry, BrickPack, BrickSize, Connector, ConnectorKind,
    PackCredit, Thumbnail,
};
use brick_core::rot::Axis;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Names, sizes, collision boxes, mesh sizes and credits.
pub const PACK_FILE: &str = "pack.json";
/// The connectors.
pub const CONNECTIONS_FILE: &str = "connections.json";
/// The meshes.
pub const GEOMETRY_FILE: &str = "geometry.bin";
/// The images of the brick picker.
pub const THUMBNAILS_FILE: &str = "thumbs.webp";

/// The number of this layout. A change of the layout needs a new number.
pub const FORMAT: u32 = 1;
/// The start of `geometry.bin`.
pub const GEOMETRY_MAGIC: &[u8; 8] = b"BRICKS01";
/// Mesh positions are multiples of 1 / 64 LDU.
pub const POSITION_SCALE: f32 = 64.0;
/// The license of the connections (B-02).
pub const CONNECTIONS_LICENSE: &str = "CC-BY-SA-4.0";

/// A box: the smallest corner, then the largest corner.
type BoxJson = [f64; 6];
/// A connector: kind, x, y, z and direction, for example `["stud", 10, 0, 0, "+y"]`.
type ConnectorJson = (String, i32, i32, i32, String);

#[derive(Serialize, Deserialize)]
struct PackJson {
    format: u32,
    version: String,
    /// A checksum of the images. The address of the image file contains it.
    images: String,
    credits: Vec<CreditJson>,
    /// The fixed colors of prints (COL-07), as sRGB.
    colors: Vec<[u8; 3]>,
    bricks: Vec<BrickJson>,
}

#[derive(Serialize, Deserialize)]
struct CreditJson {
    title: String,
    authors: String,
    license: String,
    url: String,
    changes: String,
}

#[derive(Serialize, Deserialize)]
struct BrickJson {
    id: String,
    name: String,
    family: String,
    /// Width and depth in studs, height in plates.
    size: [f32; 3],
    bounds: BoxJson,
    collision: Vec<BoxJson>,
    /// Vertices and indices of the full shape and of the simple shape.
    meshes: [[usize; 2]; 2],
    /// Left, top and size in `thumbs.webp`.
    thumbnail: Option<[u32; 3]>,
}

#[derive(Serialize, Deserialize)]
struct ConnectionsJson {
    format: u32,
    license: String,
    /// Where the data comes from and what is different from it.
    source: String,
    bricks: BTreeMap<String, Vec<ConnectorJson>>,
}

const FAMILY_NAMES: [&str; 12] = [
    "brick",
    "plate",
    "slope",
    "round",
    "panel",
    "arch",
    "windshield-wing-dish",
    "printed-tile",
    "jumper",
    "side-stud",
    "jet-engine",
    "decorative",
];
const KINDS: [(ConnectorKind, &str); 3] = [
    (ConnectorKind::Stud, "stud"),
    (ConnectorKind::Socket, "socket"),
    (ConnectorKind::Tube, "tube"),
];
/// The names of the directions, in the order of [`Axis::ALL`].
const AXIS_NAMES: [&str; 6] = ["+x", "-x", "+y", "-y", "+z", "-z"];

/// The files of a pack, without the images.
pub struct PackFiles {
    /// `pack.json`
    pub pack: Vec<u8>,
    /// `connections.json`
    pub connections: Vec<u8>,
    /// `geometry.bin`
    pub geometry: Vec<u8>,
}

/// Makes the files of a pack. `connections_source` is the text in `connections.json`
/// that names its source, and `thumbnails` is the image file. An error tells which brick
/// does not fit into the layout.
pub fn encode(
    pack: &BrickPack,
    connections_source: &str,
    thumbnails: &[u8],
) -> Result<PackFiles, String> {
    let mut colors: Vec<[u8; 3]> = Vec::new();
    let mut geometry = GEOMETRY_MAGIC.to_vec();
    let mut bricks = Vec::new();
    let mut connections = BTreeMap::new();
    for def in pack.bricks() {
        for mesh in &def.lods {
            encode_mesh(mesh, &mut colors, &mut geometry)
                .map_err(|error| format!("{}: {error}", def.id))?;
        }
        let list = def.connectors.iter().map(connector_to_json).collect();
        connections.insert(def.id.clone(), list);
        bricks.push(BrickJson {
            id: def.id.clone(),
            name: def.name.clone(),
            family: family_name(def.family).to_string(),
            size: [def.size.width, def.size.depth, def.size.height],
            bounds: box_to_json(&def.bounds),
            collision: def.collision.iter().map(box_to_json).collect(),
            meshes: [0, 1].map(|lod| [def.lods[lod].vertex_count(), def.lods[lod].indices.len()]),
            thumbnail: def.thumbnail.map(|t| [t.x, t.y, t.size]),
        });
    }
    let connections = lines(&ConnectionsJson {
        format: FORMAT,
        license: CONNECTIONS_LICENSE.to_string(),
        source: connections_source.to_string(),
        bricks: connections,
    });
    let credit = |c: &PackCredit| CreditJson {
        title: c.title.clone(),
        authors: c.authors.clone(),
        license: c.license.clone(),
        url: c.url.clone(),
        changes: c.changes.clone(),
    };
    let pack = lines(&PackJson {
        format: FORMAT,
        version: checksum(&[&connections, &geometry]),
        images: checksum(&[thumbnails]),
        credits: pack.credits.iter().map(credit).collect(),
        colors,
        bricks,
    });
    Ok(PackFiles { pack, connections, geometry })
}

/// JSON with one line for each brick, so a change of one brick is easy to see.
fn lines(value: &impl Serialize) -> Vec<u8> {
    let value = serde_json::to_value(value).expect("the structs have only plain data");
    let mut text = String::from("{\n");
    let object = value.as_object().expect("a struct is an object");
    for (i, (key, value)) in object.iter().enumerate() {
        let end = if i + 1 < object.len() { ",\n" } else { "\n" };
        let entries: Option<(char, Vec<String>, char)> = match value {
            serde_json::Value::Array(list) if key == "bricks" || key == "credits" => {
                Some(('[', list.iter().map(|entry| entry.to_string()).collect(), ']'))
            }
            serde_json::Value::Object(map) => {
                let entry = |(key, value): (&String, _)| format!("{}: {value}", quoted(key));
                Some(('{', map.iter().map(entry).collect(), '}'))
            }
            _ => None,
        };
        let shown = match entries {
            Some((open, entries, close)) => {
                format!("{open}\n    {}\n  {close}", entries.join(",\n    "))
            }
            None => value.to_string(),
        };
        text.push_str(&format!("  {}: {shown}{end}", quoted(key)));
    }
    text.push_str("}\n");
    text.into_bytes()
}

fn quoted(text: &str) -> String {
    serde_json::Value::from(text).to_string()
}

/// The version in `pack.json`. The addresses of the other files contain it.
pub fn version(pack: &[u8]) -> Result<String, String> {
    #[derive(Deserialize)]
    struct Version {
        format: u32,
        version: String,
    }
    let head: Version = parse(PACK_FILE, pack)?;
    if head.format != FORMAT {
        return Err(format!("{PACK_FILE} has the format {}, not {FORMAT}", head.format));
    }
    Ok(head.version)
}

/// Reads the files of a pack. [`BrickPack::thumbnails_url`] is then relative to the folder
/// of the pack.
pub fn decode(pack: &[u8], connections: &[u8], geometry: &[u8]) -> Result<BrickPack, String> {
    let version = version(pack)?;
    if version != checksum(&[connections, geometry]) {
        return Err("its files are from different builds".to_string());
    }
    let pack: PackJson = parse(PACK_FILE, pack)?;
    let mut connections: ConnectionsJson = parse(CONNECTIONS_FILE, connections)?;
    let mut reader = Reader { bytes: geometry };
    if reader.take(GEOMETRY_MAGIC.len())? != GEOMETRY_MAGIC {
        return Err(format!("{GEOMETRY_FILE} is not a file of this game"));
    }
    let mut bricks = Vec::with_capacity(pack.bricks.len());
    for brick in pack.bricks {
        let wrong = |what: &str| format!("{}: {what}", brick.id);
        let list = connections.bricks.remove(&brick.id).ok_or_else(|| wrong("no connectors"))?;
        let connectors: Option<Vec<_>> = list.iter().map(connector_from_json).collect();
        let family = FAMILY_NAMES.iter().position(|name| *name == brick.family);
        let mut meshes = [BrickGeometry::default(), BrickGeometry::default()];
        for (mesh, [vertices, indices]) in meshes.iter_mut().zip(brick.meshes) {
            *mesh = decode_mesh(&mut reader, vertices, indices, &pack.colors)
                .map_err(|error| wrong(&error))?;
        }
        let [width, depth, height] = brick.size;
        bricks.push(BrickDef {
            family: BrickFamily::ALL[family.ok_or_else(|| wrong("unknown family"))?],
            size: BrickSize { width, depth, height },
            bounds: box_from_json(&brick.bounds),
            collision: brick.collision.iter().map(box_from_json).collect(),
            connectors: connectors.ok_or_else(|| wrong("unknown connector"))?,
            lods: meshes,
            thumbnail: brick.thumbnail.map(|[x, y, size]| Thumbnail { x, y, size }),
            id: brick.id,
            name: brick.name,
        });
    }
    if !reader.bytes.is_empty() {
        return Err(format!("{GEOMETRY_FILE} is too long"));
    }
    let mut result = BrickPack::new(bricks);
    let credit = |c: CreditJson| PackCredit {
        title: c.title,
        authors: c.authors,
        license: c.license,
        url: c.url,
        changes: c.changes,
    };
    result.thumbnails_url = Some(format!("{THUMBNAILS_FILE}?v={}", pack.images));
    result.credits = pack.credits.into_iter().map(credit).collect();
    match result.validate().first() {
        Some(problem) => Err(problem.clone()),
        None => Ok(result),
    }
}

fn parse<'a, T: Deserialize<'a>>(file: &str, bytes: &'a [u8]) -> Result<T, String> {
    serde_json::from_slice(bytes).map_err(|error| format!("{file}: {error}"))
}

/// FNV-1a with 64 bits. It finds files that do not belong together. It is not a
/// protection against an attack.
fn checksum(files: &[&[u8]]) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in files.iter().flat_map(|file| file.iter()) {
        hash = (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// The name of a family in `pack.json`.
pub fn family_name(family: BrickFamily) -> &'static str {
    let index = BrickFamily::ALL.iter().position(|f| *f == family);
    FAMILY_NAMES[index.expect("ALL has each family")]
}

fn box_to_json(b: &Aabb) -> BoxJson {
    [b.min.x, b.min.y, b.min.z, b.max.x, b.max.y, b.max.z]
}

fn box_from_json(b: &BoxJson) -> Aabb {
    Aabb::new(DVec3::from_slice(&b[..3]), DVec3::from_slice(&b[3..]))
}

fn connector_to_json(c: &Connector) -> ConnectorJson {
    let (_, kind) = KINDS.iter().find(|(kind, _)| *kind == c.kind).expect("KINDS has each kind");
    let axis = AXIS_NAMES[c.dir as usize];
    (kind.to_string(), c.pos.x, c.pos.y, c.pos.z, axis.to_string())
}

fn connector_from_json((kind, x, y, z, dir): &ConnectorJson) -> Option<Connector> {
    let (kind, _) = KINDS.iter().find(|(_, name)| name == kind)?;
    let axis = AXIS_NAMES.iter().position(|name| name == dir)?;
    Some(Connector { kind: *kind, pos: IVec3::new(*x, *y, *z), dir: Axis::ALL[axis] })
}

fn encode_mesh(
    mesh: &BrickGeometry,
    colors: &mut Vec<[u8; 3]>,
    out: &mut Vec<u8>,
) -> Result<(), String> {
    if mesh.vertex_count() > usize::from(u16::MAX) + 1 {
        return Err("the mesh has too many vertices".to_string());
    }
    for &value in &mesh.positions {
        let scaled = (value * POSITION_SCALE).round();
        if scaled.abs() > f32::from(i16::MAX) {
            return Err("the shape is too large".to_string());
        }
        out.extend((scaled as i16).to_le_bytes());
    }
    out.extend(mesh.normals.iter().map(|n| (n * 127.0).round() as i8 as u8));
    for tint in mesh.tints.as_chunks::<4>().0 {
        let index = if tint[3] == 0 {
            0
        } else {
            let color = [tint[0], tint[1], tint[2]];
            let known = colors.iter().position(|c| *c == color);
            1 + known.unwrap_or_else(|| {
                colors.push(color);
                colors.len() - 1
            })
        };
        out.push(u8::try_from(index).map_err(|_| "the pack has too many colors")?);
    }
    for &index in &mesh.indices {
        let index = u16::try_from(index).map_err(|_| "an index is too large")?;
        out.extend(index.to_le_bytes());
    }
    Ok(())
}

fn decode_mesh(
    reader: &mut Reader,
    vertices: usize,
    indices: usize,
    colors: &[[u8; 3]],
) -> Result<BrickGeometry, String> {
    let positions = reader.array(vertices, 6)?.as_chunks().0.iter();
    let positions = positions.map(|b| f32::from(i16::from_le_bytes(*b)) / POSITION_SCALE);
    let positions = positions.collect();
    let mut normals = Vec::with_capacity(vertices * 3);
    for n in reader.array(vertices, 3)?.as_chunks::<3>().0 {
        let n = n.map(|v| f32::from(v as i8));
        let length = n.iter().map(|v| v * v).sum::<f32>().sqrt().max(1.0);
        normals.extend(n.map(|v| v / length));
    }
    let mut tints = Vec::with_capacity(vertices * 4);
    for &index in reader.array(vertices, 1)? {
        tints.extend(match index {
            0 => [0; 4],
            n => {
                let [r, g, b] = *colors.get(usize::from(n) - 1).ok_or("unknown color")?;
                [r, g, b, 255]
            }
        });
    }
    let indices = reader.array(indices, 2)?.as_chunks().0.iter();
    let indices = indices.map(|b| u32::from(u16::from_le_bytes(*b))).collect();
    Ok(BrickGeometry { positions, normals, tints, indices })
}

struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], String> {
        let (taken, rest) =
            self.bytes.split_at_checked(count).ok_or(format!("{GEOMETRY_FILE} is too short"))?;
        self.bytes = rest;
        Ok(taken)
    }

    fn array(&mut self, count: usize, size: usize) -> Result<&'a [u8], String> {
        self.take(count.checked_mul(size).ok_or("a mesh is too large")?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use brick_fixtures::fixture_pack;

    fn fixture_files() -> (BrickPack, PackFiles) {
        let mut pack = fixture_pack();
        pack.credits.push(PackCredit {
            title: "A \"title\"".into(),
            authors: "Authors".into(),
            license: "A license".into(),
            url: "https://example.org/".into(),
            changes: "Changes".into(),
        });
        let files = encode(&pack, "a source", b"images").unwrap();
        (pack, files)
    }

    #[test]
    fn b_01_a_pack_stays_the_same_through_its_files() {
        let (pack, files) = fixture_files();
        let read = decode(&files.pack, &files.connections, &files.geometry).unwrap();
        assert_eq!(read.credits, pack.credits);
        assert_eq!(read.bricks().len(), pack.bricks().len());
        for (new, old) in read.bricks().iter().zip(pack.bricks()) {
            assert_eq!((&new.id, &new.name, new.family), (&old.id, &old.name, old.family));
            assert_eq!((new.size, new.bounds), (old.size, old.bounds));
            assert_eq!(
                (&new.collision, &new.connectors, new.thumbnail),
                (&old.collision, &old.connectors, old.thumbnail)
            );
            for (new, old) in new.lods.iter().zip(&old.lods) {
                assert_eq!((&new.tints, &new.indices), (&old.tints, &old.indices));
                let near = |a: &[f32], b: &[f32], slack: f32| {
                    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() <= slack)
                };
                assert!(near(&new.positions, &old.positions, 0.5 / POSITION_SCALE));
                assert!(near(&new.normals, &old.normals, 0.01));
            }
        }
    }

    #[test]
    fn cat_05_new_images_have_a_new_address() {
        let address = |images: &[u8]| {
            let files = encode(&fixture_pack(), "", images).unwrap();
            decode(&files.pack, &files.connections, &files.geometry).unwrap().thumbnails_url
        };
        assert!(address(b"old").unwrap().starts_with("thumbs.webp?v="));
        assert_ne!(address(b"old"), address(b"new"));
    }

    #[test]
    fn b_02_the_connections_are_a_separate_file_with_their_license() {
        let (_, files) = fixture_files();
        let connections = String::from_utf8(files.connections).unwrap();
        assert!(connections.contains("\"license\": \"CC-BY-SA-4.0\""));
        assert!(connections.contains("[\"stud\",0,0,0,\"+y\"]"));
        assert!(!String::from_utf8(files.pack).unwrap().contains("\"stud\""));
    }

    #[test]
    fn gen_02_wrong_files_are_an_error() {
        let (_, files) = fixture_files();
        let decode = |pack: &[u8], geometry: &[u8]| decode(pack, &files.connections, geometry);
        let mixed = decode(&files.pack, &files.geometry[1..]).unwrap_err();
        assert!(mixed.contains("different builds"), "{mixed}");
        assert!(decode(b"<!doctype html>", &files.geometry).unwrap_err().contains("pack.json"));
        let text = String::from_utf8(files.pack.clone()).unwrap();
        let newer = text.replace("\"format\": 1", "\"format\": 2");
        assert!(decode(newer.as_bytes(), &files.geometry).unwrap_err().contains("format 2"));
        // A file that is cut off, with a correct checksum.
        let short = &files.geometry[..files.geometry.len() - 2];
        let old = checksum(&[&files.connections, &files.geometry]);
        let forged = text.replace(&old, &checksum(&[&files.connections, short]));
        assert!(decode(forged.as_bytes(), short).unwrap_err().contains("too short"));
    }

    #[test]
    fn a_shape_that_does_not_fit_is_an_error() {
        let mut def = fixture_pack().bricks()[0].clone();
        def.lods[0].positions[0] = 600.0;
        assert!(
            encode(&BrickPack::new(vec![def]), "", b"").is_err_and(|e| e.contains("too large"))
        );
    }
}
