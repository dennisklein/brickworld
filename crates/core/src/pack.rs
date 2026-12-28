//! The brick pack (B-01): all data of the catalog bricks that the page loads.
//!
//! WHO USES WHAT. All modules read the pack through [`BrickPack`]. Only the
//! `brick-pack` crate knows the files. The build step in `tools/brickpack` writes them.
//!
//! FILES in `web/pack/` (the `brick-pack` crate defines their layout):
//!
//! ```text
//! pack.json         bricks, shapes for collision, mesh ranges, credits
//! geometry.bin      vertex and index data of all bricks, 2 levels of detail
//! connections.json  connectors, made from the LDCad Shadow Library
//! thumbs.webp       one image per brick for the brick picker (CAT-05)
//! ```
//!
//! B-02: `connections.json` is a separate file because its license is CC BY-SA 4.0.
//! The shapes come from LDraw and have CC BY. See `docs/licensing.html`.
//!
//! SPACE. All positions are in brick space: LDU, +Y up, LDraw origin (see
//! [`crate::units`]).

use crate::math::Aabb;
use crate::rot::Axis;
use glam::IVec3;
use std::collections::HashMap;

/// Index of a brick in [`BrickPack::bricks`]. It is valid only for the pack of this
/// session: a save file stores the part id text instead ([`BrickDef::id`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PartIndex(pub u16);

/// G-18: the 12 groups of the brick list, in the order of the brick picker.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BrickFamily {
    /// Basic bricks.
    Brick,
    /// Plates.
    Plate,
    /// Slopes.
    Slope,
    /// Round bricks and cones.
    Round,
    /// Panels and walls.
    Panel,
    /// Arches.
    Arch,
    /// Windshields, wings and dishes.
    WindshieldWingDish,
    /// Printed tiles.
    PrintedTile,
    /// Jumper plates.
    Jumper,
    /// Headlight bricks and side-stud bricks.
    SideStud,
    /// Jet-engine plates.
    JetEngine,
    /// Decorative bricks such as a tree or a crystal.
    Decorative,
}

impl BrickFamily {
    /// All families in the order of the brick picker.
    pub const ALL: [BrickFamily; 12] = [
        Self::Brick,
        Self::Plate,
        Self::Slope,
        Self::Round,
        Self::Panel,
        Self::Arch,
        Self::WindshieldWingDish,
        Self::PrintedTile,
        Self::Jumper,
        Self::SideStud,
        Self::JetEngine,
        Self::Decorative,
    ];

    /// G-18: the number of bricks of this family in the catalog. The sum is 80.
    pub const fn catalog_count(self) -> usize {
        match self {
            Self::Brick | Self::Plate => 12,
            Self::Slope => 10,
            Self::Round | Self::WindshieldWingDish => 8,
            Self::Panel | Self::SideStud => 5,
            Self::Arch => 4,
            Self::PrintedTile | Self::Decorative => 6,
            Self::Jumper | Self::JetEngine => 2,
        }
    }
}

/// The kind of a connector. The game has only the stud family of connections, because
/// bricks turn only in steps of 90 degrees.
///
/// A stud and a socket connect when they have the same position and opposite
/// directions. The space between four studs is not stored. The snap engine finds it:
/// a tube connects when four free studs with the direction opposite to its `dir` are
/// at the corners of a square of 20 x 20 LDU around its `pos` (SNP-05).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConnectorKind {
    /// Male, radius 6. `pos` is the center of its base. `dir` points out of the brick.
    Stud,
    /// Female, radius 6: a hole that receives one stud. This includes the hole of an
    /// underside tube and of a round brick. `pos` is the center of its opening. `dir`
    /// points out of the brick, to the brick that brings the stud.
    Socket,
    /// Male, radius 8: the outside of an underside tube. It fits in the space between
    /// four studs. `pos` and `dir` as for a socket.
    Tube,
}

/// A place where bricks connect. Positions are integers, so connected bricks have
/// exact poses. The build step reports a part whose connector is not at an integer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Connector {
    /// What it is.
    pub kind: ConnectorKind,
    /// Position in brick space (or in the space that the source of the connector names).
    pub pos: IVec3,
    /// Direction. See [`ConnectorKind`].
    pub dir: Axis,
}

/// UI-07: the size of a brick body, without studs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BrickSize {
    /// Width in studs.
    pub width: f32,
    /// Depth in studs.
    pub depth: f32,
    /// Height in plates.
    pub height: f32,
}

/// A triangle mesh in brick space.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BrickGeometry {
    /// 3 values for each vertex.
    pub positions: Vec<f32>,
    /// 3 values for each vertex.
    pub normals: Vec<f32>,
    /// RGBA for each vertex (COL-07). Alpha 0: the vertex has the body color of the
    /// brick, and paint changes it. Alpha 255: the vertex has this fixed sRGB color,
    /// for example a print.
    pub tints: Vec<u8>,
    /// 3 values for each triangle.
    pub indices: Vec<u32>,
}

impl BrickGeometry {
    /// The number of vertices.
    pub fn vertex_count(&self) -> usize {
        self.positions.len() / 3
    }
}

/// Position of the image of a brick in the image file of the pack, in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Thumbnail {
    /// Left edge.
    pub x: u32,
    /// Top edge.
    pub y: u32,
    /// Width and height.
    pub size: u32,
}

/// One brick of the catalog.
#[derive(Clone, Debug, PartialEq)]
pub struct BrickDef {
    /// LDraw part number without ".dat", for example "3001". Fixture bricks start
    /// with "fixture:". Save files store this text.
    pub id: String,
    /// CAT-04: the LDraw description, for example "Brick 2 x 4".
    pub name: String,
    /// The group in the brick picker.
    pub family: BrickFamily,
    /// The size that the panel shows.
    pub size: BrickSize,
    /// The box around the full shape, with studs.
    pub bounds: Aabb,
    /// The collision shape: boxes that the body of the brick fills. Studs are not part
    /// of it, because a stud goes into the brick above. Slopes and round shapes use
    /// some boxes as steps. The boxes have their true size. The snap engine makes
    /// them a little smaller for its test, so bricks that touch do not collide.
    pub collision: Vec<Aabb>,
    /// G-01: each brick has at least one connector.
    pub connectors: Vec<Connector>,
    /// The full shape, and the simple shape for bricks that are far away (VIS-07).
    pub lods: [BrickGeometry; 2],
    /// The image for the brick picker.
    pub thumbnail: Option<Thumbnail>,
}

/// B-02 and G-25: one entry for the credits page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackCredit {
    /// Name of the source.
    pub title: String,
    /// Its authors.
    pub authors: String,
    /// Its license.
    pub license: String,
    /// Its address.
    pub url: String,
    /// What the build step changed, as the licenses require.
    pub changes: String,
}

/// The loaded catalog. It does not change after the load.
#[derive(Clone, Debug, Default)]
pub struct BrickPack {
    bricks: Vec<BrickDef>,
    by_id: HashMap<String, PartIndex>,
    /// The sources of the data, for the credits page.
    pub credits: Vec<PackCredit>,
    /// Address of the image file that the thumbnails are in.
    pub thumbnails_url: Option<String>,
}

impl BrickPack {
    /// A pack with these bricks, in the order of the brick picker (G-18).
    pub fn new(bricks: Vec<BrickDef>) -> Self {
        let by_id = bricks
            .iter()
            .enumerate()
            .map(|(i, def)| (def.id.clone(), PartIndex(i as u16)))
            .collect();
        Self { bricks, by_id, credits: Vec::new(), thumbnails_url: None }
    }

    /// All bricks in the order of the brick picker.
    pub fn bricks(&self) -> &[BrickDef] {
        &self.bricks
    }

    /// All part indices in the order of the brick picker.
    pub fn parts(&self) -> impl Iterator<Item = PartIndex> + use<> {
        (0..self.bricks.len() as u16).map(PartIndex)
    }

    /// The brick with this index. It panics for an index of a different pack.
    pub fn brick(&self, part: PartIndex) -> &BrickDef {
        &self.bricks[part.0 as usize]
    }

    /// The brick with this index, or `None`.
    pub fn get(&self, part: PartIndex) -> Option<&BrickDef> {
        self.bricks.get(part.0 as usize)
    }

    /// The index of the brick with this part id.
    pub fn find(&self, id: &str) -> Option<PartIndex> {
        self.by_id.get(id).copied()
    }

    /// Examines the pack against this contract. It returns one text for each problem
    /// and an empty list for a correct pack. The brick pack build and the fixture
    /// tests use it.
    pub fn validate(&self) -> Vec<String> {
        let mut problems = Vec::new();
        for (i, def) in self.bricks.iter().enumerate() {
            let mut fail = |text: String| problems.push(format!("{}: {text}", def.id));
            if self.by_id.get(&def.id) != Some(&PartIndex(i as u16)) {
                fail("the id is not unique".into());
            }
            if def.name.is_empty() {
                fail("the name is empty".into());
            }
            if !def.bounds.is_valid() {
                fail("the bounds are not a box".into());
            }
            if def.collision.is_empty() {
                fail("no collision box".into());
            }
            for b in &def.collision {
                if !b.is_valid() {
                    fail("a collision box is not a box".into());
                } else if !def.bounds.contains_box(b, 0.001) {
                    fail("a collision box is outside the bounds".into());
                }
            }
            if def.connectors.is_empty() {
                fail("no connector (G-01)".into());
            }
            for c in &def.connectors {
                let p = c.pos.as_dvec3();
                if !def.bounds.contains_box(&Aabb::new(p, p), 0.001) {
                    fail("a connector is outside the bounds".into());
                }
            }
            for (lod, mesh) in def.lods.iter().enumerate() {
                let n = mesh.vertex_count();
                if n == 0 || mesh.positions.len() % 3 != 0 {
                    fail(format!("lod {lod}: no vertices"));
                }
                if mesh.normals.len() != n * 3 {
                    fail(format!("lod {lod}: wrong number of normals"));
                }
                if mesh.tints.len() != n * 4 {
                    fail(format!("lod {lod}: wrong number of tints"));
                }
                if mesh.indices.is_empty() || mesh.indices.len() % 3 != 0 {
                    fail(format!("lod {lod}: the indices are not triangles"));
                }
                if mesh.indices.iter().any(|&index| index as usize >= n) {
                    fail(format!("lod {lod}: an index is outside the vertices"));
                }
            }
        }
        problems
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn g_18_the_catalog_has_80_bricks() {
        assert_eq!(BrickFamily::ALL.iter().map(|f| f.catalog_count()).sum::<usize>(), 80);
    }
}
