/**
 * The save contract. src/save implements it.
 *
 * WORLD FILE. All data of one world (SAV-02): `WorldSave`. The game stores it in the
 * browser about 2 seconds after each change and keeps the last good copy (G-07, B-06).
 * "Download world" writes the same data as one file, save.bin.
 * PREFERENCES. `Preferences` in state.ts. They are not in the world file (G-24).
 *
 * The save module gets its data from the owners: `World.snapshot`, `Terrain.exportEdits`
 * and `CameraRig.storedPose`. It listens to `World.events.changed` and to
 * `Terrain.events.changed`. Thus a new module needs no save code if its data is in
 * one of these stores.
 */
import type { CameraPose } from './camera';
import type { Preferences } from './state';
import type { TerrainEdits } from './terrain';
import type { WorldSnapshot } from './world';

export const SAVE_FILE_NAME = 'save.bin';
/** The first 4 bytes of save.bin, as ASCII. */
export const SAVE_MAGIC = 'BRKW';
/** Increase it when `WorldSave` changes, and keep code that reads the old versions. */
export const SAVE_VERSION = 1;
/** The key of the preferences in `localStorage`. */
export const PREFERENCES_KEY = 'brickgame.preferences.v1';

export interface WorldSave {
  readonly version: typeof SAVE_VERSION;
  /** G-06. An unsigned 32-bit integer. */
  readonly seed: number;
  readonly terrain: TerrainEdits;
  readonly world: WorldSnapshot;
  /** G-28: the fly cameras of the world and of the studio. */
  readonly cameras: { readonly world: CameraPose; readonly studio: CameraPose };
  /** G-07: true if the player was in the studio. */
  readonly inStudio: boolean;
}

/**
 * 'idle'       All changes are stored.
 * 'pending'    A change waits for the automatic save.
 * 'read-only'  A different tab has the world (B-06).
 * 'error'      The browser refused to store the data.
 */
export type SaveStatus = 'idle' | 'pending' | 'read-only' | 'error';

export interface SaveService {
  readonly status: SaveStatus;
  /** Loads the stored world, or makes a new one with a random seed (G-06). */
  start(): Promise<void>;
  /** Stores all changes now. */
  flush(): Promise<void>;
  /** B-06: the three buttons of the panel. */
  downloadWorld(): Promise<void>;
  openWorld(file: Blob): Promise<void>;
  newWorld(): Promise<void>;
  loadPreferences(): unknown;
  storePreferences(preferences: Preferences): void;
}
