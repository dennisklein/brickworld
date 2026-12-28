//! Writes a test world as a file for the button "Open world".
//!
//! ```text
//! cargo run --package e2e --bin make-world -- town 5000 save.bin
//! cargo run --package e2e --bin make-world -- catalog 80 save.bin
//! cargo run --package e2e --bin make-world -- object 600 save.bin
//! cargo run --package e2e --bin make-world -- studio 300 save.bin
//! ```

use e2e::worlds;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [kind, count, path] = args.as_slice() else {
        eprintln!("Use: make-world town|catalog|object|studio <number of bricks> <file>");
        return ExitCode::FAILURE;
    };
    let Ok(count) = count.parse::<usize>() else {
        eprintln!("\"{count}\" is not a number of bricks.");
        return ExitCode::FAILURE;
    };
    let pack = worlds::pack();
    let world = match kind.as_str() {
        "town" => worlds::town(&pack, count),
        // Each brick one time: the number has no effect.
        "catalog" => worlds::catalog(&pack),
        "object" => worlds::large_object(&pack, count),
        "studio" => worlds::large_studio_build(&pack, count),
        _ => {
            eprintln!("\"{kind}\" is not a world. Use town, catalog, object or studio.");
            return ExitCode::FAILURE;
        }
    };
    match std::fs::write(path, worlds::file(&pack, &world)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{path}: {error}");
            ExitCode::FAILURE
        }
    }
}
