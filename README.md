# Brickgame

A browser game that joins editable block terrain with real LDraw bricks. You fly through
an endless world, shape the ground, build with bricks that snap as real ones do, and fly
your own spaceships.

The game is written in Rust, compiled to WebAssembly, and draws with WebGL 2. It is a
static page with no server program. It is in development: `status.html` of each build
shows the status of each feature.

You need [rustup](https://rustup.rs) and [trunk](https://trunkrs.dev) 0.22.

```sh
trunk serve --features fixtures   # then open http://localhost:5173/?fixtures&flat
cargo xtask check                 # all checks
trunk build --release             # the page in dist/
```

- [CLAUDE.md](CLAUDE.md): rules for contributors, crates and commands.
- [docs/architecture.html](docs/architecture.html): how the crates fit together.
- [docs/licensing.html](docs/licensing.html): licenses of the brick data.

The code has the [MIT license](LICENSE). Brick shapes come from the LDraw parts library
(CC BY) and connection data comes from the LDCad Shadow Library (CC BY-SA 4.0).
LEGO is a trademark of the LEGO Group, which does not sponsor or endorse this project.
