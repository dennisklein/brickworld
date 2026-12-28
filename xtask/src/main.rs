//! The commands of the repository.
//!
//! ```text
//! cargo xtask check            runs all checks of CI, in the order of CI
//! cargo xtask status           examines and counts the feature status files
//! cargo xtask status --html    also writes the status page (dist/status.html)
//! cargo xtask offline          writes the service worker (dist/sw.js)
//! ```

mod offline;
mod status;

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

/// The steps of `cargo xtask check`. CI runs the same command.
#[rustfmt::skip]
const CHECKS: [(&str, &[&str]); 8] = [
    ("format", &["cargo", "fmt", "--all", "--check"]),
    ("status files", &["cargo", "run", "--quiet", "--package", "xtask", "--", "status"]),
    ("clippy", &[
        "cargo", "clippy", "--workspace", "--all-targets", "--all-features", "--", "-D", "warnings",
    ]),
    ("clippy for the browser", &[
        "cargo", "clippy", "--target", "wasm32-unknown-unknown", "--workspace", "--all-features",
        "--exclude", "xtask", "--exclude", "e2e", "--exclude", "brickpack", "--", "-D", "warnings",
    ]),
    ("tests", &["cargo", "test", "--all-features"]),
    ("tests without dev mode", &["cargo", "test", "--package", "brickgame"]),
    ("page", &["trunk", "build", "--release"]),
    ("browser tests", &["cargo", "test", "--package", "e2e"]),
];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask is in the repository")
        .to_path_buf()
}

/// The folder of the built page. Trunk gives the one of the build that is in progress.
fn dist() -> PathBuf {
    std::env::var_os("TRUNK_STAGING_DIR").map_or_else(|| root().join("dist"), PathBuf::from)
}

fn check() -> Result<(), String> {
    for (name, command) in CHECKS {
        println!("\n== {name}: {}", command.join(" "));
        let status = Command::new(command[0]).args(&command[1..]).current_dir(root()).status();
        match status {
            Ok(status) if status.success() => {}
            Ok(_) => return Err(format!("The step \"{name}\" failed.")),
            Err(error) => return Err(format!("Could not start {}: {error}", command[0])),
        }
    }
    println!("\nAll checks passed.");
    Ok(())
}

fn status(args: &[String]) -> Result<(), String> {
    let report = status::collect(&root().join("docs"))?;
    print!("{}", report.summary());
    if args.iter().any(|arg| arg == "--html") {
        let dir = dist();
        let file = dir.join("status.html");
        std::fs::create_dir_all(&dir)
            .and_then(|()| std::fs::write(&file, report.html()))
            .map_err(|error| format!("{}: {error}", file.display()))?;
        println!("wrote {}", file.display());
    }
    if report.problems.is_empty() { Ok(()) } else { Err(report.problems.join("\n")) }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("check") => check(),
        Some("status") => status(&args[1..]),
        Some("offline") => offline::write(&root().join(offline::TEMPLATE), &dist()),
        _ => Err("Use: cargo xtask check | cargo xtask status [--html] | cargo xtask offline"
            .to_string()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
