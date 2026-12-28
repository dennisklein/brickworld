//! Joins `docs/features.json` with `docs/status/*.json` and `docs/deviations/*.json`.
//! `CLAUDE.md` describes the file formats.

use serde_json::Value;
use std::collections::BTreeSet;
use std::fmt::Write;
use std::path::Path;

/// The permitted values of a status, from the start to the end of the work.
pub const STATUSES: [&str; 4] = ["open", "partial", "done", "verified"];
/// The module of the test thread. Only it can set "verified".
const QA: &str = "qa";

/// What one module says about one item.
pub struct Note {
    pub module: String,
    pub status: String,
    pub text: String,
}

/// One feature or solution of the feature list.
pub struct Item {
    pub id: String,
    pub group: String,
    pub title: String,
    pub text: String,
    pub owner: String,
    /// What Dennis decided for this item after the feature list, or empty.
    pub decision: String,
    pub status: String,
    pub notes: Vec<Note>,
}

/// One difference from the feature list.
pub struct Deviation {
    pub module: String,
    pub ids: Vec<String>,
    pub what: String,
    pub why: String,
}

/// All status data, and what is wrong with the files.
pub struct Report {
    pub items: Vec<Item>,
    pub deviations: Vec<Deviation>,
    pub problems: Vec<String>,
}

fn text(value: &Value, key: &str) -> String {
    value.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn read(path: &Path) -> Result<Value, String> {
    let content =
        std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    serde_json::from_str(&content).map_err(|error| format!("{}: {error}", path.display()))
}

/// The JSON files of a folder, as (module name, content), in the order of the names.
fn read_dir(dir: &Path) -> Result<Vec<(String, Value)>, String> {
    let entries = std::fs::read_dir(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    let mut paths: Vec<_> =
        entries.filter_map(|entry| entry.ok().map(|entry| entry.path())).collect();
    paths.retain(|path| path.extension().is_some_and(|extension| extension == "json"));
    paths.sort();
    let module = |path: &Path| path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    paths.iter().map(|path| Ok((module(path), read(path)?))).collect()
}

/// Reads the files below `docs`. A file that is not JSON is an error. All other
/// faults go into [`Report::problems`], so one run shows all of them.
pub fn collect(docs: &Path) -> Result<Report, String> {
    let mut problems = Vec::new();
    let features = read(&docs.join("features.json"))?;
    let list = features.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut items: Vec<Item> = list
        .iter()
        .map(|item| Item {
            id: text(item, "id"),
            group: text(item, "group"),
            title: text(item, "title"),
            text: text(item, "text"),
            owner: text(item, "owner"),
            decision: text(item, "decision"),
            status: STATUSES[0].to_string(),
            notes: Vec::new(),
        })
        .collect();
    // An id goes into the status page as text and as a link target.
    let plain =
        |id: &str| !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    for item in items.iter().filter(|item| !plain(&item.id)) {
        problems.push(format!(
            "features.json: \"{}\" is not an id of letters, digits and \"-\"",
            item.id
        ));
    }
    let mut modules: BTreeSet<String> = items.iter().map(|item| item.owner.clone()).collect();
    modules.insert(QA.to_string());

    for (module, data) in read_dir(&docs.join("status"))? {
        let file = format!("status/{module}.json");
        if !modules.contains(&module) {
            problems.push(format!("{file}: unknown module"));
        }
        let entries = data.get("items").and_then(Value::as_object).cloned().unwrap_or_default();
        for (id, entry) in entries {
            let status = text(&entry, "status");
            let Some(item) = items.iter_mut().find(|item| item.id == id) else {
                problems.push(format!("{file}: unknown id {id}"));
                continue;
            };
            if !STATUSES.contains(&status.as_str()) {
                problems.push(format!("{file}: {id} has the unknown status \"{status}\""));
            } else if status == "verified" && module != QA {
                problems.push(format!("{file}: {id}: only {QA}.json can use \"verified\""));
            } else {
                item.notes.push(Note {
                    module: module.clone(),
                    status,
                    text: text(&entry, "note"),
                });
            }
        }
    }
    for item in &mut items {
        // The owner sets the status. The test thread can replace it.
        let by = |module: &str| item.notes.iter().find(|note| note.module == module);
        if let Some(note) = by(QA).or_else(|| by(&item.owner)) {
            item.status = note.status.clone();
        }
    }

    let mut deviations = Vec::new();
    for (module, data) in read_dir(&docs.join("deviations"))? {
        let list = data.get("deviations").and_then(Value::as_array).cloned().unwrap_or_default();
        for (index, entry) in list.iter().enumerate() {
            let at = format!("deviations/{module}.json #{}", index + 1);
            let ids = entry.get("ids").and_then(Value::as_array).cloned().unwrap_or_default();
            let ids: Vec<String> =
                ids.iter().filter_map(Value::as_str).map(str::to_string).collect();
            let deviation = Deviation {
                module: module.clone(),
                ids,
                what: text(entry, "what"),
                why: text(entry, "why"),
            };
            for (key, value) in [("what", &deviation.what), ("why", &deviation.why)] {
                if value.is_empty() {
                    problems.push(format!("{at}: \"{key}\" is empty"));
                }
            }
            if deviation.ids.is_empty() {
                problems.push(format!("{at}: \"ids\" is empty"));
            }
            for id in deviation.ids.iter().filter(|id| !items.iter().any(|item| &item.id == *id)) {
                problems.push(format!("{at}: unknown id {id}"));
            }
            deviations.push(deviation);
        }
    }
    Ok(Report { items, deviations, problems })
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

const STYLE: &str = r":root{color-scheme:light dark;--open:#b9b4a6;--partial:#fac80a;--done:#58ab41;--verified:#1e5aa8}
body{font:16px/1.5 system-ui,sans-serif;max-width:1100px;margin:auto;padding:24px}
table{border-collapse:collapse;width:100%}td,th{text-align:left;vertical-align:top;padding:8px 12px 8px 0;border-bottom:1px solid #8884}
td:first-child{white-space:nowrap;font-weight:600}
.stud{display:inline-block;width:14px;height:14px;border-radius:50%;border:2px solid #0006;vertical-align:-2px}
.open{background:var(--open)}.partial{background:var(--partial)}.done{background:var(--done)}.verified{background:var(--verified)}
.wall{display:flex;flex-wrap:wrap;gap:4px;margin:16px 0}.wall a{line-height:0}
.sum{display:flex;gap:24px;flex-wrap:wrap}.sum b{font-size:28px;display:block}";

impl Report {
    fn count(&self, status: &str) -> usize {
        self.items.iter().filter(|item| item.status == status).count()
    }

    /// The counts, as text for the terminal.
    pub fn summary(&self) -> String {
        let mut out = String::new();
        for status in STATUSES {
            let _ = writeln!(out, "{status:<10}{:>4}", self.count(status));
        }
        let _ = writeln!(out, "{:<10}{:>4}", "deviations", self.deviations.len());
        out
    }

    /// The status page.
    pub fn html(&self) -> String {
        let stud = |status: &str| format!("<span class=\"stud {status}\"></span>");
        let mut out = format!(
            "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\
             <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\n\
             <title>Brickgame feature status</title>\n<style>\n{STYLE}\n</style></head><body>\n\
             <h1>Brickgame feature status</h1>\n\
             <p>Each stud is one feature or solution of the feature list. The owner module sets \
             the status. The test thread sets \"verified\".</p>\n<div class=\"sum\">"
        );
        for status in STATUSES {
            let _ =
                write!(out, "<div><b>{}</b>{} {status}</div>", self.count(status), stud(status));
        }
        let _ =
            write!(out, "<div><b>{}</b>total</div></div>\n<div class=\"wall\">", self.items.len());
        for item in &self.items {
            let (id, title, status) = (escape(&item.id), escape(&item.title), &item.status);
            let _ = write!(
                out,
                "<a href=\"#{id}\" title=\"{id} {title}: {status}\">{}</a>",
                stud(status)
            );
        }
        out.push_str("</div>\n<h2>Deviations from the feature list</h2>\n");
        if self.deviations.is_empty() {
            out.push_str("<p>None.</p>\n");
        } else {
            out.push_str("<table><tr><th>Items</th><th>What is different</th><th>Reason</th><th>Module</th></tr>\n");
            for deviation in &self.deviations {
                let ids = deviation.ids.iter().map(|id| escape(id));
                let ids: Vec<String> =
                    ids.map(|id| format!("<a href=\"#{id}\">{id}</a>")).collect();
                let (what, why, module) =
                    (escape(&deviation.what), escape(&deviation.why), escape(&deviation.module));
                let _ = writeln!(
                    out,
                    "<tr><td>{}</td><td>{what}</td><td>{why}</td><td>{module}</td></tr>",
                    ids.join(" ")
                );
            }
            out.push_str("</table>\n");
        }
        let mut groups: Vec<&str> = Vec::new();
        for item in &self.items {
            if !groups.contains(&item.group.as_str()) {
                groups.push(&item.group);
            }
        }
        for group in groups {
            let _ = writeln!(
                out,
                "<h2>{}</h2>\n<table><tr><th>Id</th><th>Item</th><th>Module</th><th>Status</th></tr>",
                escape(group)
            );
            for item in self.items.iter().filter(|item| item.group == group) {
                let (id, status) = (escape(&item.id), &item.status);
                let _ = write!(
                    out,
                    "<tr id=\"{id}\"><td>{} {id}</td><td><b>{}</b><br>{}",
                    stud(status),
                    escape(&item.title),
                    escape(&item.text)
                );
                if !item.decision.is_empty() {
                    let _ = write!(out, "<br><b>Decision:</b> {}", escape(&item.decision));
                }
                for note in item.notes.iter().filter(|note| !note.text.is_empty()) {
                    let _ =
                        write!(out, "<br><i>{}: {}</i>", escape(&note.module), escape(&note.text));
                }
                let _ =
                    writeln!(out, "</td><td>{}</td><td>{status}</td></tr>", escape(&item.owner));
            }
            out.push_str("</table>\n");
        }
        out.push_str("</body></html>\n");
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// Makes a `docs` folder with these files in the temporary folder of the system.
    fn docs(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("brickgame-status-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for folder in ["status", "deviations"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        let features = r#"{"items":[
            {"id":"A-01","group":"One","title":"First <b>","text":"t","owner":"snap"},
            {"id":"A-02","group":"One","title":"Second","text":"t","owner":"ui"},
            {"id":"B-01","group":"Two","title":"Third","text":"t","owner":"ui","decision":"d & e"}]}"#;
        std::fs::write(dir.join("features.json"), features).unwrap();
        for (file, content) in files {
            std::fs::write(dir.join(file), content).unwrap();
        }
        dir
    }

    #[test]
    fn the_owner_sets_the_status_and_qa_can_replace_it() {
        let dir = docs(
            "ok",
            &[
                (
                    "status/snap.json",
                    r#"{"items":{"A-01":{"status":"done","note":"n"},"A-02":{"status":"done"}}}"#,
                ),
                ("status/ui.json", r#"{"items":{"B-01":{"status":"partial"}}}"#),
                ("status/qa.json", r#"{"items":{"A-01":{"status":"verified"}}}"#),
                ("deviations/ui.json", r#"{"deviations":[{"ids":["B-01"],"what":"w","why":"y"}]}"#),
            ],
        );
        let report = collect(&dir).unwrap();
        assert_eq!(report.problems, Vec::<String>::new());
        let status: Vec<&str> = report.items.iter().map(|item| item.status.as_str()).collect();
        // A-02 stays open: snap is not its owner.
        assert_eq!(status, ["verified", "open", "partial"]);
        assert!(
            report.summary().contains("verified     1")
                && report.summary().contains("deviations   1")
        );
        let html = report.html();
        assert!(html.contains("First &lt;b&gt;") && html.contains("<i>snap: n</i>"));
        assert!(html.contains("<b>Decision:</b> d &amp; e"));
        assert!(html.contains("<h2>Two</h2>") && html.contains("<a href=\"#B-01\">B-01</a>"));
    }

    #[test]
    fn reports_each_fault_of_the_files() {
        let dir = docs(
            "bad",
            &[
                (
                    "status/snap.json",
                    r#"{"items":{"A-01":{"status":"verified"},"X-99":{"status":"done"},"A-02":{"status":"ready"}}}"#,
                ),
                ("status/nobody.json", r#"{"items":{}}"#),
                (
                    "deviations/ui.json",
                    r#"{"deviations":[{"ids":["X-99"],"what":"","why":"y"},{"what":"w","why":"y"}]}"#,
                ),
            ],
        );
        let problems = collect(&dir).unwrap().problems.join("\n");
        for part in [
            "A-01: only qa.json can use \"verified\"",
            "unknown id X-99",
            "unknown status \"ready\"",
            "status/nobody.json: unknown module",
            "#1: \"what\" is empty",
            "#1: unknown id X-99",
            "#2: \"ids\" is empty",
        ] {
            assert!(problems.contains(part), "{part} is not in:\n{problems}");
        }
        // An id with HTML in it is a fault, and the page shows it as text.
        let features =
            r#"{"items":[{"id":"A<1>","group":"g","title":"t","text":"t","owner":"ui"}]}"#;
        std::fs::write(dir.join("features.json"), features).unwrap();
        let report = collect(&dir).unwrap();
        assert!(report.problems.join("\n").contains("\"A<1>\" is not an id"));
        assert!(report.html().contains("A&lt;1&gt;") && !report.html().contains("A<1>"));

        std::fs::write(dir.join("status/ui.json"), "{").unwrap();
        assert!(collect(&dir).is_err());
    }

    #[test]
    fn the_files_of_the_repository_are_correct() {
        let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs");
        let report = collect(&docs).unwrap();
        assert_eq!(report.problems, Vec::<String>::new());
        assert_eq!(report.items.len(), 157);
    }
}
