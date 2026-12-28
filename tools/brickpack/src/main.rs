//! Makes the brick pack (B-01) in `web/pack/` from the LDraw parts library and the
//! LDCad Shadow Library:
//!
//! ```text
//! cargo run --release --package brickpack
//! ```
//!
//! With `-- --preview`, it also makes images in `data/preview/` that show each brick from
//! below, its simple shape and its collision boxes. Look at them when you add a brick.
//!
//! The source libraries go into `data/`, which is not in the repository. The output in
//! `web/pack/` is in the repository, so the page builds without the libraries.
//! `catalog.rs` has the brick list. `docs/licensing.html` has the rules for the data.
//!
//! The tool stops with a message if a brick has no connection data (G-01), if a file has
//! no free license (B-02), or if the result does not agree with the pack contract.

mod catalog;
mod collision;
mod ldraw;
mod mesh;
mod raster;
mod snap;
mod source;
mod thumbs;

use brick_core::glam::Vec3;
use brick_core::math::Aabb;
use brick_core::pack::{
    BrickDef, BrickFamily, BrickPack, BrickSize, Connector, ConnectorKind, PackCredit,
};
use brick_core::units::{PLATE, STUD, STUD_HEIGHT};
use brick_pack::format::{self, CONNECTIONS_FILE, GEOMETRY_FILE, PACK_FILE, THUMBNAILS_FILE};
use ldraw::{Library, to_brick_space};
use mesh::Detail;
use std::path::Path;
use std::process::ExitCode;

const LDRAW_URL: &str = "https://www.ldraw.org/";
const SHADOW_URL: &str = "https://github.com/RolandMelkert/LDCadShadowLibrary";
const SHAPE_CHANGES: &str = "Selected 80 parts, joined their subfiles into triangle meshes, turned \
    them so that +Y is up, made simple shapes and collision boxes, and rendered the images.";
const CONNECTION_CHANGES: &str = "Selected 80 parts, joined the data of their subfiles, changed the \
    cylinders into studs, sockets and tubes with integer positions, and added the open ends of the \
    underside tubes from the LDraw shapes.";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("The brick pack was not made. {message}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let data = root.join("data");
    let shadow = source::SHADOW.get(&data)?;
    let library = Library::new(source::LDRAW.get(&data)?, shadow.clone());
    let colors = library.colors()?;

    let mut bricks = Vec::new();
    let mut images = Vec::new();
    let mut failed = Vec::new();
    println!(
        "{:9} {:>4} {:>4} {:>4} {:>6} {:>6} {:>5}  size and name",
        "brick", "stud", "sock", "tube", "full", "simple", "boxes"
    );
    for (family, ids) in catalog::CATALOG {
        for id in ids {
            let (def, image) = match build_brick(&library, &colors, family, id) {
                Ok(brick) => brick,
                Err(error) => {
                    failed.push(format!("{id}: {error}"));
                    continue;
                }
            };
            let count = |kind| def.connectors.iter().filter(|c| c.kind == kind).count();
            println!(
                "{id:9} {:4} {:4} {:4} {:6} {:6} {:5}  {} x {} x {}  {}",
                count(ConnectorKind::Stud),
                count(ConnectorKind::Socket),
                count(ConnectorKind::Tube),
                def.lods[0].indices.len() / 3,
                def.lods[1].indices.len() / 3,
                def.collision.len(),
                def.size.width,
                def.size.depth,
                def.size.height,
                def.name,
            );
            let thumbnail = Some(thumbs::place(bricks.len()));
            bricks.push(BrickDef { thumbnail, ..def });
            images.push(image);
        }
    }

    if !failed.is_empty() {
        return Err(failed.join("\n"));
    }

    if std::env::args().any(|argument| argument == "--preview") {
        preview(&bricks, &data.join("preview"))?;
    }

    let mut pack = BrickPack::new(bricks);
    pack.credits = credits(&library);
    let problems = pack.validate();
    if !problems.is_empty() {
        return Err(format!("It does not agree with the contract:\n{}", problems.join("\n")));
    }
    let source =
        format!("{SHADOW_URL}, revision {}. {CONNECTION_CHANGES}", source::SHADOW.revision());
    let images = thumbs::sheet(&images)?;
    let files = format::encode(&pack, &source, &images)?;
    let output = root.join("web/pack");
    let license = shadow.join("LICENSE.md");
    let license = std::fs::read(&license).map_err(|e| format!("{}: {e}", license.display()))?;
    for (name, bytes) in [
        (PACK_FILE, files.pack),
        (CONNECTIONS_FILE, files.connections),
        (GEOMETRY_FILE, files.geometry),
        (THUMBNAILS_FILE, images),
        ("LICENSE-connections.md", license),
    ] {
        println!("{name}: {} KB", bytes.len().div_ceil(1000));
        std::fs::write(output.join(name), bytes).map_err(|e| format!("{name}: {e}"))?;
    }
    Ok(())
}

fn build_brick(
    library: &Library,
    colors: &std::collections::HashMap<u32, [u8; 3]>,
    family: BrickFamily,
    id: &str,
) -> Result<(BrickDef, Vec<[u8; 4]>), String> {
    let name = format!("{id}.dat");
    let title = library.file(&name)?.title.clone();
    if title.starts_with("~Moved") {
        return Err(format!("the part has a different number: {title}"));
    }
    let shape = library.shape(&name)?;
    let snaps = library.snaps(&name)?;
    let body = collision::body_bounds(&shape).ok_or("the part has no shape")?;
    let (connectors, left_out) = snap::connectors(&snaps, &shape.tubes, &body);
    for text in left_out {
        println!("{id}: this connector is off the grid and is left out: {text}");
    }
    // G-01: the data must have each stud that the shape has.
    for (end, dir) in &shape.studs {
        let (end, dir) = (to_brick_space(*end), to_brick_space(*dir));
        let is_there = |c: &Connector| {
            let along = c.dir.vector();
            let near = (c.pos + along * STUD_HEIGHT).as_dvec3().distance(end) < 0.1;
            c.kind == ConnectorKind::Stud && near && along.as_dvec3().dot(dir) > 0.99
        };
        if !connectors.iter().any(is_there) {
            return Err(format!("the stud that ends at {end} has no connection data (G-01)"));
        }
    }
    if !connectors.iter().any(|c| c.kind == ConnectorKind::Socket) {
        return Err("the part has no connection data for a socket (G-01)".to_string());
    }
    let collision = collision::boxes(&shape, &connectors);
    let detail = match family {
        BrickFamily::Decorative => Detail::PLANT,
        _ => Detail::USUAL,
    };
    let lods = mesh::build(&shape, colors, &collision, &connectors, detail)?;
    let edges: Vec<_> = shape.edges.iter().map(|edge| edge.map(to_brick_space)).collect();
    let image = thumbs::draw(&lods[0], &edges);
    let points = lods.iter().flat_map(|mesh| mesh.positions.as_chunks::<3>().0);
    let points = points.map(|p| Vec3::from_array(*p).as_dvec3());
    // The collision boxes come from the LDraw shape, which can be some hundredths larger
    // than the meshes.
    let bounds = Aabb::of_points(points.chain([body.min, body.max]));
    let bounds = bounds.ok_or("the part has no shape")?;
    // One digit. An LDraw shape can be some hundredths smaller than the brick.
    let studs = |length: f64, unit: i32| {
        let count = length / f64::from(unit);
        let whole = count.round();
        if (count - whole).abs() < 0.06 {
            whole as f32
        } else {
            (count * 10.0).round() as f32 / 10.0
        }
    };
    let size = body.max - body.min;
    let def = BrickDef {
        id: id.to_string(),
        name: title.split_whitespace().collect::<Vec<_>>().join(" "),
        family,
        size: BrickSize {
            width: studs(size.x, STUD),
            depth: studs(size.z, STUD),
            height: studs(size.y, PLATE),
        },
        bounds,
        collision,
        connectors,
        lods,
        thumbnail: None,
    };
    Ok((def, image))
}

/// Images for the developer, in the order of the brick picker.
fn preview(bricks: &[BrickDef], folder: &Path) -> Result<(), String> {
    std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    type View = fn(&BrickDef) -> thumbs::Image;
    let views: [(&str, View); 4] = [
        ("below.webp", |def| thumbs::draw_from(&def.lods[0], &[], -35.0)),
        ("simple.webp", |def| thumbs::draw(&def.lods[1], &[])),
        ("simple-below.webp", |def| thumbs::draw_from(&def.lods[1], &[], -35.0)),
        ("collision.webp", |def| thumbs::draw(&mesh::of_boxes(&def.collision), &[])),
    ];
    for (name, view) in views {
        let images: Vec<thumbs::Image> = bricks.iter().map(view).collect();
        let path = folder.join(name);
        std::fs::write(&path, thumbs::sheet(&images)?).map_err(|e| format!("{name}: {e}"))?;
        println!("{}", path.display());
    }
    Ok(())
}

/// B-02: the sources, for the credits page.
fn credits(library: &Library) -> Vec<PackCredit> {
    vec![
        PackCredit {
            title: "The LDraw Parts Library".to_string(),
            authors: library.authors().join(", "),
            license: library.licenses().join(", "),
            url: LDRAW_URL.to_string(),
            changes: SHAPE_CHANGES.to_string(),
        },
        PackCredit {
            title: "The LDCad Shadow Library".to_string(),
            authors: "Roland Melkert and contributors".to_string(),
            license: "CC BY-SA 4.0".to_string(),
            url: SHADOW_URL.to_string(),
            changes: CONNECTION_CHANGES.to_string(),
        },
    ]
}
