//! The content of the credits page (G-25, B-02).

use brick_core::pack::PackCredit;

/// The license text of the game.
pub const LICENSE: &str = include_str!("../../../LICENSE");
/// The legal notes at the end of the page.
pub const NOTES: [&str; 2] = [
    "LEGO is a trademark of the LEGO Group, which does not sponsor or endorse this game.",
    "LDraw is a trademark of the Estate of James Jessiman.",
];
/// The Rust libraries that the page contains: name and license. The first ones are the
/// external crates of the root `Cargo.toml`, and the last ones are what those need.
const LIBRARIES: [(&str, &str); 18] = [
    ("bytemuck", "Zlib, Apache-2.0 or MIT"),
    ("console_error_panic_hook", "Apache-2.0 or MIT"),
    ("glam", "MIT or Apache-2.0"),
    ("glow", "MIT, Apache-2.0 or Zlib"),
    ("js-sys", "MIT or Apache-2.0"),
    ("serde", "MIT or Apache-2.0"),
    ("serde_json", "MIT or Apache-2.0"),
    ("wasm-bindgen", "MIT or Apache-2.0"),
    ("wasm-bindgen-futures", "MIT or Apache-2.0"),
    ("web-sys", "MIT or Apache-2.0"),
    ("cfg-if", "MIT or Apache-2.0"),
    ("futures-util", "MIT or Apache-2.0"),
    ("itoa", "MIT or Apache-2.0"),
    ("memchr", "Unlicense or MIT"),
    ("pin-project-lite", "Apache-2.0 or MIT"),
    ("slab", "MIT"),
    ("slotmap", "Zlib"),
    ("zmij", "MIT"),
];

/// A text with an address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub text: String,
    pub url: Option<String>,
}

/// One source of the game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub title: Link,
    /// Lines with a name and a text.
    pub lines: Vec<(&'static str, String)>,
    pub licenses: Vec<Link>,
}

/// The address of a Creative Commons license, for example of "CC BY-SA 4.0".
fn license_url(license: &str) -> Option<String> {
    let (kind, version) = license.strip_prefix("CC ")?.split_once(' ')?;
    let kind = kind.to_lowercase();
    Some(format!("https://creativecommons.org/licenses/{kind}/{version}/"))
}

fn licenses(text: &str) -> Vec<Link> {
    let names = text.split([',', ';']).flat_map(|part| part.split(" and ")).map(str::trim);
    let names = names.filter(|name| !name.is_empty());
    names.map(|name| Link { text: name.to_string(), url: license_url(name) }).collect()
}

/// The entries of the page: the game, then the sources of the brick pack.
pub fn entries(pack: &[PackCredit]) -> Vec<Entry> {
    let game = Entry {
        title: Link {
            text: "Brickgame".into(),
            url: Some(env!("CARGO_PKG_REPOSITORY").to_string()),
        },
        lines: vec![
            ("Authors", "The brickworld authors".into()),
            ("Sounds", "The code of the game makes all sounds.".into()),
        ],
        licenses: licenses("MIT"),
    };
    let sources = pack.iter().map(|credit| Entry {
        title: Link {
            text: credit.title.clone(),
            url: credit.url.starts_with("https://").then(|| credit.url.clone()),
        },
        lines: vec![("Authors", credit.authors.clone()), ("Changes", credit.changes.clone())],
        licenses: licenses(&credit.license),
    });
    std::iter::once(game).chain(sources).collect()
}

/// The Rust libraries, with their addresses and licenses.
pub fn libraries() -> impl Iterator<Item = (Link, &'static str)> {
    LIBRARIES.iter().map(|(name, license)| {
        let url = Some(format!("https://crates.io/crates/{name}"));
        (Link { text: name.to_string(), url }, *license)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn credit(license: &str, url: &str) -> PackCredit {
        PackCredit {
            title: "Parts".into(),
            authors: "A, B".into(),
            license: license.into(),
            url: url.into(),
            changes: "Joined the shapes.".into(),
        }
    }

    #[test]
    fn b_02_each_source_has_authors_changes_and_a_link_to_its_license() {
        let entries = entries(&[credit("CC BY-SA 4.0", "https://example.org/")]);
        assert_eq!(entries.len(), 2);
        let source = &entries[1];
        assert_eq!(source.title.url.as_deref(), Some("https://example.org/"));
        assert_eq!(source.lines[0], ("Authors", "A, B".to_string()));
        assert_eq!(source.lines[1], ("Changes", "Joined the shapes.".to_string()));
        let url = "https://creativecommons.org/licenses/by-sa/4.0/";
        assert_eq!(source.licenses[0].url.as_deref(), Some(url));
    }

    #[test]
    fn b_02_a_source_can_have_two_licenses() {
        let entries = entries(&[credit("CC BY 2.0, CC BY 4.0", "javascript:alert()")]);
        let texts: Vec<_> = entries[1].licenses.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(texts, ["CC BY 2.0", "CC BY 4.0"]);
        assert_eq!(entries[1].title.url, None, "only web addresses become links");
    }

    #[test]
    fn g_25_the_page_names_each_external_library_of_the_game() {
        // Only the build tools use these.
        let tools = ["image-webp"];
        let manifest = include_str!("../../../Cargo.toml");
        let start = manifest.find("[workspace.dependencies]").unwrap();
        let section = manifest[start..].lines().skip(1).take_while(|line| !line.starts_with('['));
        let names = section.filter(|line| !line.contains("path =") && !line.starts_with('#'));
        let names = names.filter_map(|line| line.split_once(" = ")).map(|(name, _)| name);
        for name in names.filter(|name| !tools.contains(name)) {
            assert!(LIBRARIES.iter().any(|(library, _)| *library == name), "add {name}");
        }
        assert!(LICENSE.starts_with("MIT License"));
    }
}
