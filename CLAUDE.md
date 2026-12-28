# Brickgame

Brickgame is a browser game: you fly through a block terrain and build on it with real
LDraw bricks. It is a static page (TypeScript, Vite, three.js with WebGPU and a WebGL 2
fallback). The specification is the feature list. `docs/features.json` has each feature
and solution with its id, for example `SNP-05` or `G-14`. Where a solution (`C-`, `G-`,
`B-`) changes a feature, the solution wins.

Terms: a **brick** is one piece from the catalog. An **object** is a group of bricks that
moves as one unit. A **terrain block** is one plate-size block of the ground, not a brick.

## Commands

| Command             | Result                                                              |
| ------------------- | ------------------------------------------------------------------- |
| `npm ci`            | Installs the dependencies.                                          |
| `npm run dev`       | Starts the page. Add `?fixtures` to the address for fixture bricks. |
| `npm run check`     | Runs all checks of CI. Run it before each push.                     |
| `npm run typecheck` | TypeScript.                                                         |
| `npm run lint`      | ESLint, with the module rules below.                                |
| `npm run format`    | Prettier. `npm run format:check` only examines.                     |
| `npm run test`      | Unit tests (Vitest): `*.test.ts` files adjacent to the code.        |
| `npm run build`     | The production build in `dist/`, with `dist/status.html`.           |
| `npm run e2e`       | Browser tests (Playwright) in `e2e/`. They need the build.          |
| `npm run status`    | Examines and counts the feature status files.                       |

## Folders and owners

Each thread of the work owns its folders and edits only them.

| Folder                                       | Owner thread                       | Status file       |
| -------------------------------------------- | ---------------------------------- | ----------------- |
| `src/core`, `src/app`, `fixtures`            | Foundation (contracts)             | `foundation.json` |
| `src/pack`, `tools/brickpack`, `public/pack` | Brick pack                         | `pack.json`       |
| `src/snap`                                   | Snap engine                        | `snap.json`       |
| `src/terrain` (also the Terrain tool)        | Terrain                            | `terrain.json`    |
| `src/render`                                 | Rendering                          | `render.json`     |
| `src/input`, `src/camera`, `src/ui`          | Camera and UI                      | `ui.json`         |
| `src/save`                                   | Save                               | `save.json`       |
| `src/bricktools`                             | Brick tools (brick, paint, delete) | `bricktools.json` |
| `src/studio`, `src/remote`                   | Studio and remote control          | `studio.json`     |
| `src/audio`, `src/start`                     | Sound, start screen, offline use   | `sound.json`      |
| `e2e`                                        | Test and tune                      | `qa.json`         |

## Module rules

1. `src/core` contains the contracts between modules. Read the comment at the top of a
   core file before you use it. `src/core/game.ts` lists all parts of the game and the
   order in which they start.
2. A module imports only from `@core/...` and from its own folder. ESLint examines this.
3. Each module has one `index.ts`. It is a stub until its thread replaces it. Keep its
   exported names and types, because `src/app/main.ts` imports them. Do not edit
   `src/app/main.ts` for your module.
4. Import three.js only from `'three/webgpu'`.
5. Lengths are in LDU. Use the constants of `src/core/units.ts`, not the numbers 20, 8 or 24.
6. Change the game state only with the functions of `src/core/state.ts`. Change bricks and
   objects only with the methods of `World`. Change terrain only with `Terrain.setBlocks`.
7. Fixture bricks (`fixtures/`) are for tests and for `src/app/dev.ts` only. They are not
   LDraw models, and the game never shows a substitute for a brick (GEN-02).
8. Put the feature id into the name of each test that proves a feature.
9. `package.json` and `package-lock.json` are shared by all threads. Add a dependency only
   if you must, and name it in the pull request. `happy-dom` is there for tests that need
   a DOM: start the test file with `// @vitest-environment happy-dom`.

## How to change a contract

If your module needs a change in `src/core`:

- Make the smallest change, and prefer one that only adds something.
- Put it in its own commit (`feat(core): ...`), with tests.
- All modules and stubs must compile after it.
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
