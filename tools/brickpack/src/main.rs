//! Makes the brick pack (B-01) in `web/pack/` from the LDraw parts library and the
//! LDCad Shadow Library. Run it with `cargo run --package brickpack`.
//!
//! This file is a stub. The Brick pack thread writes the tool. `docs/licensing.html`
//! has the rules for the data and what is known about the sources.
//!
//! The tool downloads the source libraries into `data/`, which is not in the
//! repository. Its output in `web/pack/` is in the repository, so the page builds
//! without the libraries.

use brick_core::pack::BrickFamily;

fn main() {
    let count: usize = BrickFamily::ALL.iter().map(|family| family.catalog_count()).sum();
    eprintln!("brickpack is not written. It will make a pack of {count} bricks (G-18).");
    std::process::exit(1);
}
