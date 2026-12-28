//! Writes the service worker of a build: `dist/sw.js` (B-09).
//!
//! The worker keeps all files of one release in the browser. This program gives it the
//! list of the files. `crates/start/src/sw.js` has the rules of the worker.

use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;

/// The script without the file list, relative to the repository.
pub const TEMPLATE: &str = "crates/start/src/sw.js";
/// Files that the game does not load.
const NOT_FOR_PLAYERS: [&str; 4] =
    ["status.html", "sw.js", "pack/README.txt", "pack/LICENSE-connections.md"];
/// The files whose content goes into the script, with their types: they keep their
/// address when their content changes.
const TEXTS: [(&str, &str); 3] = [
    ("index.html", "text/html; charset=utf-8"),
    ("manifest.webmanifest", "application/manifest+json"),
    (PACK, "application/json"),
];
const PACK: &str = "pack/pack.json";
/// The files that the game loads with a version in the address, and the field of
/// `pack.json` that has the version (`crates/pack/src/web.rs`).
const VERSIONED: [(&str, &str); 3] = [
    ("pack/connections.json", "version"),
    ("pack/geometry.bin", "version"),
    ("pack/thumbs.webp", "images"),
];

/// The content of each file by its path below `dir`, with "/" between the names.
fn read(dir: &Path, prefix: &str, files: &mut BTreeMap<String, Vec<u8>>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        // Trunk has its own hidden files in the folder during the build.
        if name.starts_with('.') {
            continue;
        }
        let path = format!("{prefix}{name}");
        if entry.file_type()?.is_dir() {
            read(&entry.path(), &format!("{path}/"), files)?;
        } else if !NOT_FOR_PLAYERS.contains(&path.as_str()) {
            files.insert(path, std::fs::read(entry.path())?);
        }
    }
    Ok(())
}

/// The script for these files.
fn script(template: &str, mut files: BTreeMap<String, Vec<u8>>) -> Result<String, String> {
    let mut hasher = DefaultHasher::new();
    (template, &files).hash(&mut hasher);
    let version = format!("{:016x}", hasher.finish());

    let pack = files.get(PACK).ok_or(format!("the build has no {PACK}"))?;
    let pack: Value = serde_json::from_slice(pack).map_err(|error| format!("{PACK}: {error}"))?;
    let mut texts = Vec::new();
    for (path, kind) in TEXTS {
        let content = files.remove(path).ok_or(format!("the build has no {path}"))?;
        let content = String::from_utf8(content).map_err(|error| format!("{path}: {error}"))?;
        // The address of the page is the folder.
        let address = if path == "index.html" { "./" } else { path };
        texts.push(json!([address, kind, content]));
    }
    for (path, field) in VERSIONED {
        let content = files.remove(path).ok_or(format!("the build has no {path}"))?;
        let version = pack[field].as_str().ok_or(format!("{PACK} has no \"{field}\""))?;
        files.insert(format!("{path}?v={version}"), content);
    }
    let addresses: Vec<&String> = files.keys().collect();

    let mut script = template.to_string();
    for (place, value) in [
        (r#""{VERSION}""#, json!(version)),
        (r#"["{FILES}"]"#, json!(addresses)),
        (r#"["{TEXTS}"]"#, json!(texts)),
    ] {
        if script.matches(place).count() != 1 {
            return Err(format!("{TEMPLATE} must have {place} one time"));
        }
        script = script.replace(place, &value.to_string());
    }
    Ok(script)
}

/// Writes `sw.js` for the files in `dist`.
pub fn write(template: &Path, dist: &Path) -> Result<(), String> {
    let fail = |path: &Path, error| format!("{}: {error}", path.display());
    let text = std::fs::read_to_string(template).map_err(|error| fail(template, error))?;
    let mut files = BTreeMap::new();
    read(dist, "", &mut files).map_err(|error| fail(dist, error))?;
    let file = dist.join("sw.js");
    std::fs::write(&file, script(&text, files)?).map_err(|error| fail(&file, error))?;
    println!("wrote {}", file.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCRIPT: &str = include_str!("../../crates/start/src/sw.js");

    fn build() -> BTreeMap<String, Vec<u8>> {
        let files = [
            ("index.html", "<p>\"page\"</p>"),
            ("manifest.webmanifest", "{}"),
            ("game-0123.wasm", "program"),
            (PACK, r#"{"version":"aa","images":"bb"}"#),
            ("pack/connections.json", "{}"),
            ("pack/geometry.bin", "shapes"),
            ("pack/thumbs.webp", "images"),
        ];
        files.map(|(path, content)| (path.to_string(), content.into())).into()
    }

    #[test]
    fn b_09_the_worker_has_all_files_with_the_addresses_that_the_game_uses() {
        let script = script(SCRIPT, build()).unwrap();
        let files = r#"const FILES = ["game-0123.wasm","pack/connections.json?v=aa","pack/geometry.bin?v=aa","pack/thumbs.webp?v=bb"];"#;
        assert!(script.contains(files), "{script}");
        assert!(script.contains(r#"["./","text/html; charset=utf-8","<p>\"page\"</p>"]"#));
        assert!(!script.contains("{VERSION}"));
    }

    #[test]
    fn b_09_each_change_of_a_file_gives_a_different_worker() {
        let first = script(SCRIPT, build()).unwrap();
        assert_eq!(first, script(SCRIPT, build()).unwrap());
        let mut changed = build();
        changed.insert("pack/geometry.bin".into(), b"other shapes".into());
        assert_ne!(first, script(SCRIPT, changed).unwrap());
    }

    #[test]
    fn b_09_a_build_without_a_necessary_file_stops() {
        for path in ["index.html", PACK, "pack/geometry.bin"] {
            let mut files = build();
            files.remove(path);
            assert!(script(SCRIPT, files).unwrap_err().contains(path));
        }
    }
}
