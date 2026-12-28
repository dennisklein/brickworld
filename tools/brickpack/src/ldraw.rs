//! Reads LDraw files and joins the subfiles of a part into one shape.
//!
//! Everything in this file is in LDraw space (-Y is up). `to_brick_space` converts.

use crate::snap::{self, Snap, SnapLine};
use crate::source::shadow_name;
use brick_core::glam::{DMat3, DVec3};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// The color code of the body color, which the player selects.
pub const BODY_COLOR: u32 = 16;

/// The licenses that permit the use of a file in the pack (B-02), and their names.
const LICENSES: [(&str, &str); 3] = [
    ("Redistributable under CCAL version 2.0 : see CAreadme.txt", "CC BY 2.0"),
    ("Licensed under CC BY 2.0 and CC BY 4.0 : see CAreadme.txt", "CC BY 2.0 and CC BY 4.0"),
    ("Licensed under CC BY 4.0 : see CAreadme.txt", "CC BY 4.0"),
];

/// An LDraw point (x, y, z) is (x, -y, -z) in brick space. See `brick_core::units`.
pub fn to_brick_space(p: DVec3) -> DVec3 {
    DVec3::new(p.x, -p.y, -p.z)
}

/// A position and an orientation, which can also scale and mirror.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub pos: DVec3,
    pub ori: DMat3,
}

impl Pose {
    pub const IDENTITY: Pose = Pose { pos: DVec3::ZERO, ori: DMat3::IDENTITY };

    pub fn point(&self, p: DVec3) -> DVec3 {
        self.pos + self.ori * p
    }

    /// The pose of something with the pose `inner` in the space of this pose.
    pub fn then(&self, inner: &Pose) -> Pose {
        Pose { pos: self.point(inner.pos), ori: self.ori * inner.ori }
    }
}

/// What a triangle belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Body,
    /// A stud, on the top or on a side.
    Stud,
    /// A tube or a solid pin of the underside.
    Tube,
}

#[derive(Clone, Debug)]
pub struct Triangle {
    /// Counterclockwise when you look at the front.
    pub points: [DVec3; 3],
    /// An LDraw color code.
    pub color: u32,
    pub role: Role,
}

/// All triangles and sharp edges of a part.
#[derive(Clone, Debug, Default)]
pub struct Shape {
    pub triangles: Vec<Triangle>,
    pub edges: Vec<[DVec3; 2]>,
    /// The end of each stud: its position and its direction.
    pub studs: Vec<(DVec3, DVec3)>,
    /// The end of each open underside tube: its position and its direction.
    pub tubes: Vec<(DVec3, DVec3)>,
}

enum Line {
    File { color: u32, pose: Pose, name: String, inverted: bool },
    Triangle { color: u32, points: [DVec3; 3], both_sides: bool },
    Edge([DVec3; 2]),
}

/// One LDraw file.
pub struct File {
    pub title: String,
    pub author: String,
    /// The name of its license.
    license: &'static str,
    lines: Vec<Line>,
    /// The connection lines of the shadow file with the same name.
    snaps: Vec<SnapLine>,
}

impl File {
    fn role(&self) -> Option<Role> {
        let title = self.title.trim_start_matches(['~', '=']);
        if title.starts_with("Stud Tube") {
            Some(Role::Tube)
        } else if title.starts_with("Stud") {
            Some(Role::Stud)
        } else {
            None
        }
    }
}

/// The two libraries, with a cache of the files.
pub struct Library {
    ldraw: PathBuf,
    shadow: PathBuf,
    files: RefCell<BTreeMap<String, Rc<File>>>,
}

impl Library {
    pub fn new(ldraw: PathBuf, shadow: PathBuf) -> Self {
        Self { ldraw, shadow, files: RefCell::default() }
    }

    /// The colors of `LDConfig.ldr`: LDraw code to sRGB.
    pub fn colors(&self) -> Result<HashMap<u32, [u8; 3]>, String> {
        let path = self.ldraw.join("LDConfig.ldr");
        let text = std::fs::read_to_string(&path).map_err(|e| format!("LDConfig.ldr: {e}"))?;
        Ok(parse_colors(&text))
    }

    /// The authors of all files that the tool used, without duplicates.
    pub fn authors(&self) -> Vec<String> {
        let files = self.files.borrow();
        // "James Jessiman [PTadmin]": the text in brackets is the name of an account.
        let name = |file: &Rc<File>| match file.author.split_once('[') {
            Some((name, rest)) if name.trim().is_empty() => rest.trim_end_matches(']').to_string(),
            Some((name, _)) => name.trim().to_string(),
            None => file.author.trim().to_string(),
        };
        let mut names: Vec<String> = files.values().map(name).filter(|n| !n.is_empty()).collect();
        names.sort();
        names.dedup();
        names
    }

    /// The licenses of all files that the tool used, without duplicates.
    pub fn licenses(&self) -> Vec<&'static str> {
        let mut names: Vec<_> = self.files.borrow().values().map(|file| file.license).collect();
        names.sort_unstable();
        names.dedup();
        names
    }

    /// The file with this name, as it is in an LDraw line: `3001.dat`, `s\3001s01.dat`.
    pub fn file(&self, name: &str) -> Result<Rc<File>, String> {
        let name = normal_name(name);
        if let Some(file) = self.files.borrow().get(&name) {
            return Ok(file.clone());
        }
        let text = read(&self.ldraw, &name)
            .ok_or_else(|| format!("{name} is not in the LDraw library"))?;
        let file = parse(&text, read(&self.shadow, shadow_name(&name)).as_deref())
            .map_err(|error| format!("{name}: {error}"))?;
        let file = Rc::new(file);
        self.files.borrow_mut().insert(name, file.clone());
        Ok(file)
    }

    /// The full shape of a part.
    pub fn shape(&self, name: &str) -> Result<Shape, String> {
        let mut shape = Shape::default();
        let from = Context { pose: Pose::IDENTITY, color: BODY_COLOR, inverted: false, role: None };
        self.add(&*self.file(name)?, from, &mut shape)?;
        Ok(shape)
    }

    fn add(&self, file: &File, context: Context, shape: &mut Shape) -> Result<(), String> {
        let Context { pose, inverted, .. } = context;
        let role = context.role.or(file.role());
        // A group file has only references to tubes, and a hollow stud can have a tube
        // in it.
        if role == Some(Role::Tube)
            && file.title.starts_with("Stud Tube Open")
            && !["Group", "without Outer"].iter().any(|word| file.title.contains(word))
        {
            // The primitive goes from 0 to -4 along its Y axis. Its open end is at -4.
            let (start, end) = (pose.point(DVec3::ZERO), pose.point(DVec3::NEG_Y * 4.0));
            shape.tubes.push((end, (end - start).normalize()));
        }
        if role == Some(Role::Stud) && context.role.is_none() && !file.title.contains("Group") {
            let (start, end) = (pose.point(DVec3::ZERO), pose.point(DVec3::NEG_Y * 4.0));
            shape.studs.push((end, (end - start).normalize()));
        }
        // 16 is the color of the reference. 24 is only for edges.
        let real = |color: u32| if color == BODY_COLOR { context.color } else { color };
        for line in &file.lines {
            match line {
                Line::File { color, pose: inner, name, inverted: invert } => {
                    let context = Context {
                        pose: pose.then(inner),
                        color: real(*color),
                        inverted: inverted ^ invert ^ (inner.ori.determinant() < 0.0),
                        role,
                    };
                    self.add(&*self.file(name)?, context, shape)?;
                }
                Line::Triangle { color, points, both_sides } => {
                    let [a, b, c] = points.map(|p| pose.point(p));
                    let (front, back) = ([a, b, c], [a, c, b]);
                    let (color, role) = (real(*color), role.unwrap_or(Role::Body));
                    if !inverted || *both_sides {
                        shape.triangles.push(Triangle { points: front, color, role });
                    }
                    if inverted || *both_sides {
                        shape.triangles.push(Triangle { points: back, color, role });
                    }
                }
                Line::Edge(points) => shape.edges.push(points.map(|p| pose.point(p))),
            }
        }
        Ok(())
    }

    /// G-01: the connection data of a part. Many parts have no line of their own: the
    /// data comes from the shadow files of their subfiles.
    pub fn snaps(&self, name: &str) -> Result<Vec<Snap>, String> {
        let file = self.file(name)?;
        let mut snaps = Vec::new();
        for line in &file.lines {
            if let Line::File { pose, name, .. } = line {
                snaps.extend(self.snaps(name)?.iter().filter_map(|snap| snap.placed(pose)));
            }
        }
        self.apply_shadow(&file.snaps, &mut snaps)?;
        Ok(snaps)
    }

    /// Changes the inherited `snaps` as the lines of one shadow file say.
    fn apply_shadow(&self, lines: &[SnapLine], snaps: &mut Vec<Snap>) -> Result<(), String> {
        for line in lines {
            match line {
                SnapLine::Clear { id: None } => snaps.clear(),
                SnapLine::Clear { id } => snaps.retain(|snap| snap.id != *id),
                SnapLine::Cylinder { snap, grid } => {
                    snaps.extend(grid.iter().filter_map(|at| snap.placed(at)));
                }
                SnapLine::Include { name, pose, grid } => {
                    // Only the lines of that shadow file, not what it gets from subfiles.
                    let mut included = Vec::new();
                    self.apply_shadow(&self.file(name)?.snaps, &mut included)?;
                    for at in grid {
                        let at = at.then(pose);
                        snaps.extend(included.iter().filter_map(|snap| snap.placed(&at)));
                    }
                }
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
struct Context {
    pose: Pose,
    color: u32,
    inverted: bool,
    role: Option<Role>,
}

fn normal_name(name: &str) -> String {
    name.trim().to_lowercase().replace('\\', "/")
}

/// The text of a file below `parts` or `p`. Old files are not always UTF-8.
fn read(library: &Path, name: &str) -> Option<String> {
    let paths = ["parts", "p"].map(|folder| library.join(folder).join(name));
    let bytes = paths.iter().find_map(|path| std::fs::read(path).ok())?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn parse_colors(text: &str) -> HashMap<u32, [u8; 3]> {
    let mut colors = HashMap::new();
    for line in text.lines().filter(|line| line.contains("!COLOUR")) {
        let words: Vec<&str> = line.split_whitespace().collect();
        let after = |key: &str| {
            words.iter().position(|w| *w == key).and_then(|i| words.get(i + 1)).copied()
        };
        let code = after("CODE").and_then(|code| code.parse().ok());
        let value =
            after("VALUE").and_then(|v| u32::from_str_radix(v.trim_start_matches('#'), 16).ok());
        if let (Some(code), Some(value)) = (code, value) {
            colors.insert(code, rgb(value));
        }
    }
    colors
}

/// The sRGB values of 0xRRGGBB.
pub fn rgb(value: u32) -> [u8; 3] {
    [(value >> 16) as u8, (value >> 8) as u8, value as u8]
}

/// Reads one LDraw file and the shadow file with the same name.
fn parse(text: &str, shadow: Option<&str>) -> Result<File, String> {
    let mut file = File {
        title: String::new(),
        author: String::new(),
        license: "",
        lines: Vec::new(),
        snaps: Vec::new(),
    };
    let mut license = None;
    // The state of the BFC lines: which side of a polygon is its front.
    let (mut certified, mut clockwise, mut clip, mut invert_next) = (false, false, true, false);
    for (number, line) in text.lines().enumerate() {
        let line = line.trim();
        let (kind, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let rest = rest.trim();
        let wrong = || format!("line {} is not correct: {line}", number + 1);
        match kind {
            "0" => {
                if number == 0 {
                    file.title = rest.to_string();
                } else if let Some(author) = rest.strip_prefix("Author:") {
                    file.author = author.trim().to_string();
                } else if let Some(text) = rest.strip_prefix("!LICENSE") {
                    license = Some(text.trim().to_string());
                } else if let Some(options) = rest.strip_prefix("BFC") {
                    for option in options.split_whitespace() {
                        match option {
                            "CERTIFY" => certified = true,
                            "NOCERTIFY" => certified = false,
                            "CW" => clockwise = true,
                            "CCW" => clockwise = false,
                            "CLIP" => clip = true,
                            "NOCLIP" => clip = false,
                            "INVERTNEXT" => invert_next = true,
                            _ => {}
                        }
                    }
                }
            }
            "1" => {
                let (color, rest) = rest.split_once(char::is_whitespace).ok_or_else(wrong)?;
                let mut rest = rest.trim_start();
                let mut values = [0.0; 12];
                for value in &mut values {
                    let (word, after) = rest.split_once(char::is_whitespace).ok_or_else(wrong)?;
                    *value = word.parse().map_err(|_| wrong())?;
                    rest = after.trim_start();
                }
                let pose = pose(&values);
                let color = parse_color(color).ok_or_else(wrong)?;
                let inverted = std::mem::take(&mut invert_next);
                file.lines.push(Line::File { color, pose, name: normal_name(rest), inverted });
            }
            "2" | "3" | "4" => {
                let mut words = rest.split_whitespace();
                let color = words.next().and_then(parse_color).ok_or_else(wrong)?;
                let values: Vec<f64> = words.map_while(|word| word.parse().ok()).collect();
                let corners: usize = kind.parse().map_err(|_| wrong())?;
                if values.len() < corners * 3 {
                    return Err(wrong());
                }
                let mut points: Vec<DVec3> = values
                    .as_chunks()
                    .0
                    .iter()
                    .take(corners)
                    .map(|p| DVec3::from_array(*p))
                    .collect();
                if corners == 2 {
                    file.lines.push(Line::Edge([points[0], points[1]]));
                    continue;
                }
                if clockwise {
                    points.reverse();
                }
                let both_sides = !certified || !clip;
                for points in triangles_of(&points) {
                    file.lines.push(Line::Triangle { color, points, both_sides });
                }
            }
            // 5 is a line that shows only at the outline of a round shape.
            _ => {}
        }
    }
    let license = license.ok_or("the file has no license")?;
    let known = LICENSES.iter().find(|(text, _)| *text == license);
    file.license = known.ok_or_else(|| format!("the license is not permitted: {license}"))?.1;
    if let Some(shadow) = shadow {
        file.snaps = snap::parse(shadow)?;
    }
    Ok(file)
}

/// A pose from the 12 numbers of an LDraw line: x y z, then a matrix row by row.
pub fn pose(v: &[f64; 12]) -> Pose {
    let row = |i: usize| DVec3::new(v[i], v[i + 1], v[i + 2]);
    Pose { pos: row(0), ori: DMat3::from_cols(row(3), row(6), row(9)).transpose() }
}

/// A color code, or a direct color such as `0x2FF8000`.
fn parse_color(word: &str) -> Option<u32> {
    match word.strip_prefix("0x") {
        Some(hex) => u32::from_str_radix(hex, 16).ok(),
        None => word.parse().ok(),
    }
}

/// A polygon with 3 or 4 corners as triangles. For a quad that is not convex, it uses
/// the diagonal that is inside.
fn triangles_of(p: &[DVec3]) -> Vec<[DVec3; 3]> {
    let normal = |a: DVec3, b: DVec3, c: DVec3| (b - a).cross(c - a);
    match *p {
        [a, b, c] => vec![[a, b, c]],
        [a, b, c, d] => {
            if normal(a, b, c).dot(normal(a, c, d)) >= 0.0 {
                vec![[a, b, c], [a, c, d]]
            } else {
                vec![[a, b, d], [b, c, d]]
            }
        }
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str =
        "0 Test\n0 Author: A\n0 !LICENSE Licensed under CC BY 4.0 : see CAreadme.txt\n";

    fn triangles(body: &str) -> Vec<([DVec3; 3], bool)> {
        let file = parse(&format!("{HEAD}{body}"), None).unwrap();
        let triangle = |line: &Line| match line {
            Line::Triangle { points, both_sides, .. } => Some((*points, *both_sides)),
            _ => None,
        };
        file.lines.iter().filter_map(triangle).collect()
    }

    #[test]
    fn the_front_of_a_polygon_follows_the_bfc_lines() {
        let polygon = "3 16 0 0 0 1 0 0 0 1 0";
        let ccw = triangles(&format!("0 BFC CERTIFY CCW\n{polygon}"));
        let cw = triangles(&format!("0 BFC CERTIFY CW\n{polygon}"));
        assert_eq!(ccw, [([DVec3::ZERO, DVec3::X, DVec3::Y], false)]);
        assert_eq!(cw, [([DVec3::Y, DVec3::X, DVec3::ZERO], false)]);
        assert!(triangles(polygon)[0].1, "a file without BFC data shows both sides");
    }

    #[test]
    fn a_quad_that_is_not_convex_gets_the_inner_diagonal() {
        let area = |t: &[DVec3; 3]| (t[1] - t[0]).cross(t[2] - t[0]).z;
        let quad = triangles("4 16 0 0 0 4 0 0 1 1 0 0 4 0");
        assert!(quad.iter().all(|(t, _)| area(t) > 0.0));
        assert_eq!(quad.iter().map(|(t, _)| area(t)).sum::<f64>(), 8.0);
    }

    #[test]
    fn b_02_a_file_without_a_free_license_is_an_error() {
        assert!(parse("0 Test\n", None).is_err());
        assert!(
            parse("0 Test\n0 !LICENSE Not redistributable : see NonCAreadme.txt", None).is_err()
        );
    }

    #[test]
    fn a_reference_keeps_a_name_with_spaces_and_its_matrix() {
        let text = format!("{HEAD}1 4 1 2 3 0 0 -1 0 1 0 1 0 0 s\\a b.dat\n");
        let file = parse(&text, None).unwrap();
        let Line::File { color: 4, pose, name, inverted: false } = &file.lines[0] else { panic!() };
        assert_eq!(name, "s/a b.dat");
        assert_eq!(pose.point(DVec3::X), DVec3::new(1.0, 2.0, 4.0));
    }

    #[test]
    fn reads_the_colors_of_ldconfig() {
        let text = "0 !COLOUR Red   CODE   4   VALUE #B40000   EDGE #333333";
        assert_eq!(parse_colors(text)[&4], [0xB4, 0, 0]);
    }
}
