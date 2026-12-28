# Brickgame

Brickgame is a browser game: you fly through a block terrain and build on it with real
LDraw bricks. It is a static page, written in Rust, compiled to WebAssembly, and it draws
with WebGL 2. It has no server program. The specification is the feature list.
`docs/features.json` has each feature and solution with its id, for example `SNP-05` or
`G-14`. Where a solution (`C-`, `G-`, `B-`) changes a feature, the solution wins. A
`decision` in that file is what Dennis decided after the feature list, and it wins over both.

Terms: a **brick** is one piece from the catalog. An **object** is a group of bricks that
moves as one unit. A **terrain block** is one plate-size block of the ground, not a brick.

## Commands

The tools are `rustup` (it reads `rust-toolchain.toml`) and `trunk` 0.22.

| Command                                | Result                                                             |
| -------------------------------------- | ------------------------------------------------------------------ |
| `cargo xtask check`                    | Runs all checks of CI. Run it before each push.                    |
| `cargo test`                           | Unit tests of all crates, on the developer PC.                     |
| `cargo test --all-features`            | The same, with the tests of dev mode.                              |
| `cargo clippy --workspace --all-targets --all-features` | Lints. CI permits no warning.                     |
| `cargo fmt --all`                      | Formats the code.                                                  |
| `trunk serve --features fixtures`      | Starts the page at `localhost:5173`. Add `?fixtures&flat` to the address for fixture bricks and the flat terrain. |
| `trunk build --release`                | The page for GitHub Pages in `dist/`, with `dist/status.html`.     |
| `cargo test --package e2e`             | Browser tests in `e2e/`. They need `dist/` and Chrome.             |
| `cargo run --release --package brickpack` | Makes the brick pack in `web/pack/` again, after a change of the brick list in `tools/brickpack/src/catalog.rs`. Add `-- --preview` for test images in `data/preview/`. |
| `cargo xtask status`                   | Examines and counts the feature status files.                      |
| `cargo xtask offline`                  | Writes `dist/sw.js` for offline use. `trunk build` runs it.        |

## Crates and owners

Each thread of the work owns its folders and edits only them.

| Folder                                         | Owner thread                       | Status file       |
| ---------------------------------------------- | ---------------------------------- | ----------------- |
| `crates/core`, `crates/app`, `crates/fixtures`, `xtask`, `web/index.html`, `web/style.css` | Foundation (contracts) | `foundation.json` |
| `crates/pack`, `tools/brickpack`, `web/pack`   | Brick pack                         | `pack.json`       |
| `crates/snap`                                  | Snap engine                        | `snap.json`       |
| `crates/terrain` (also the Terrain tool)       | Terrain                            | `terrain.json`    |
| `crates/render`                                | Rendering                          | `render.json`     |
| `crates/input`, `crates/camera`, `crates/ui`   | Camera and UI                      | `ui.json`         |
| `crates/save`                                  | Save                               | `save.json`       |
| `crates/tools`                                 | Brick tools (brick, paint, delete) | `bricktools.json` |
| `crates/studio`, `crates/remote`               | Studio and remote control          | `studio.json`     |
| `crates/audio`, `crates/start`                 | Sound, start screen, offline use   | `sound.json`      |
| `e2e`                                          | Test and tune                      | `qa.json`         |

The crate of `crates/<name>` is `brick-<name>`. The crate of `crates/app` is `brickgame`.

## Module rules

1. `brick-core` contains the contracts between modules. Read the comment at the top of a
   core file before you use it. `crates/core/src/game.rs` has the `Game` struct with all
   parts of the game, and the order of one frame.
2. A module crate depends only on `brick-core`, and on `brick-fixtures` below
   `[dev-dependencies]`. Do not add a dependency on a different module crate. What two
   modules share goes through a contract in `brick-core`.
3. Each module crate has one or more `create_*` functions in its `lib.rs`. They are stubs
   until the thread of the module replaces their bodies. Keep their names and types,
   because `brickgame` calls them. Do not edit `crates/app` for your module.
4. Services do not keep references to each other. A call gets what it needs as a
   parameter (`SnapContext`, `SaveContext`, `UiFrame`, `RenderFrame`). A tool or feature
   gets `&mut Game`. There are no callbacks: read the changes with
   `World::events_since`, one time in each frame, and `Terrain::changes`. Only tools
   call `Terrain::set_blocks`, so all later parts of the frame see the change.
5. The game has one thread and no step of a frame can wait. Do long work in small parts
   across frames. Use a future only for a load at the start (`SaveService::load`,
   `load_brick_pack`).
6. Keep logic free of browser calls, so that `cargo test` can run it on the developer PC.
   Put calls of `web-sys`, `js-sys` and `glow` into a thin part of the crate. Code that
   needs WebGL goes behind `#[cfg(target_arch = "wasm32")]` (see `crates/render`).
7. The repository has no JavaScript file, except the service worker in `crates/start`
   (`sw.js`). Make the HTML of the UI from Rust with `web-sys`.
   A module that needs CSS keeps the file in its crate and adds it as a `<style>` element
   at its start (`include_str!`). The element ids of the page are in `core/src/ui.rs`.
8. Lengths are in LDU. Use the constants of `core/src/units.rs`, not the numbers 20, 8 or 24.
   Use `glam` through `brick_core::glam`: `IVec3` for brick positions and cells, `DVec3`
   for camera, objects and rays.
9. Change the game state only with the methods of `GameState`. Change bricks and objects
   only with the methods of `World`. Change terrain only with `Terrain::set_blocks`.
10. Fixture bricks (`brick-fixtures`) are for tests and for dev mode only. They are not
    LDraw models, and the game never shows a substitute for a brick (GEN-02).
11. Put the feature id into the name of each test that proves a feature, for example
    `snp_05_a_tube_goes_between_four_studs`.
12. Write `unsafe` only for the WebGL calls of `glow`, with a `SAFETY` comment.
13. The root `Cargo.toml` and `Cargo.lock` are shared by all threads. The root file lists
    the permitted external crates. Add one only if you must, and name it in the pull
    request. Features of `web-sys` go into the `Cargo.toml` of your crate.

## How to change a contract

If your module needs a change in `brick-core`:

- Make the smallest change, and prefer one that only adds something.
- Put it in its own commit (`feat(core): ...`), with tests.
- All crates and stubs must compile after it. A new method of a service trait needs an
  implementation in `core/src/null.rs` and in `crates/fixtures`.
- List it in the pull request below the heading "Contract changes".

These things never change, because save files contain them: the numbering of `Rot`, the
order of `COLORS`, the bits of `BlockValue`. A change to `WorldSave` needs a new
`SAVE_VERSION` and code that reads the old version.

## Feature status and deviations

- `docs/status/<module>.json`: `{ "items": { "SNP-05": { "status": "done", "note": "..." } } }`.
  The status is `open`, `partial` or `done`. Only `qa.json` can use `verified`. Edit only
  the file of your module. You can add an item that a different module owns, to tell
  what your module did for it.
- `docs/deviations/<module>.json`: `{ "deviations": [{ "ids": ["G-08"], "what": "...", "why": "..." }] }`.
  Record each difference from the feature list there, with its reason.
- `dist/status.html` shows the two lists as one page.

## Git

- Conventional Commits with short bullet points in the body.
- Each commit is one logical, complete step that helps a future reader. No history of
  trial and error, no session links, no text about "now" or "today".
- A pull request merges with a merge commit when CI and a code review pass.

## Licenses

The code has the MIT license. LDraw part data has CC BY and LDCad connection data has
CC BY-SA 4.0. `docs/licensing.html` has the rules for the brick pack.
