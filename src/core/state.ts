/**
 * The game state for tools and modes, and the rules that change it.
 *
 * PLACES. The game has three places: the world, the studio and remote control.
 * TOOLS. One tool is active at a time (G-08): Terrain, Brick, Paint or Delete.
 *
 * All modules read this state from one `Store`. They change it only with the
 * functions of this file, so each rule has one implementation:
 *
 *   store.update((state) => pressTool(state, 'paint'));
 *
 * Brick, object and terrain data are not here. See world.ts and terrain.ts.
 */
import { type ColorId, DEFAULT_COLOR, isColorId } from './colors';
import type { PartId } from './pack';
import { type Axis, ROT_IDENTITY, type Rot, rotTurn } from './rot';
import { SNAP_AUTO, type SnapMode } from './snap';
import {
  RECENT_BRICK_COUNT,
  RENDER_DISTANCE_DEFAULT,
  RENDER_DISTANCE_MAX,
  RENDER_DISTANCE_MIN,
  SNAP_DISTANCE_MAX_STUDS,
  SNAP_DISTANCE_MIN_STUDS,
  SNAP_KEY_STEP_STUDS,
} from './units';
import type { ObjectId } from './world';

export type Place = 'world' | 'studio' | 'remote';
export type ToolId = 'terrain' | 'brick' | 'paint' | 'delete';
/** The tools that build. P or R again goes back to the last one of them (G-08). */
export type BuildToolId = 'terrain' | 'brick';
/** OBJ-07: the studio has the Brick tool and its remove switch. It has no paint. */
export type StudioToolId = 'brick' | 'delete';
export type PickerId = 'brick' | 'color';

export interface Settings {
  /** UI-03, in chunks. */
  readonly renderDistance: number;
  /** UI-04. */
  readonly blockSeams: boolean;
  /** UI-05, C-08. */
  readonly alternatingColors: boolean;
  /** G-25: 0 to 1. */
  readonly volume: number;
  /** G-25: 1 is the usual speed. */
  readonly mouseSensitivity: number;
}

export interface GameState {
  readonly place: Place;
  /** The tool in the world. */
  readonly tool: ToolId;
  readonly buildTool: BuildToolId;
  readonly studioTool: StudioToolId;
  /** WLD-07: new terrain blocks are smooth tiles. */
  readonly tileMode: boolean;
  readonly picker: PickerId | null;
  /** The browser gave the mouse to the game (CAM-05). The input module sets it. */
  readonly pointerLocked: boolean;
  /** B-06: a different tab has the world. This tab cannot build. The save module sets it. */
  readonly readOnly: boolean;
  /** The held brick. Null until the brick pack is there. */
  readonly part: PartId | null;
  /** The direction of the held brick, relative to the frame that it joins. */
  readonly rot: Rot;
  readonly color: ColorId;
  readonly snap: SnapMode;
  /** G-18: the last bricks that the player used. The newest is first. */
  readonly recentParts: readonly PartId[];
  /** The object that the player controls. Not null exactly when `place` is 'remote'. */
  readonly remoteObject: ObjectId | null;
  readonly settings: Settings;
}

export const DEFAULT_SETTINGS: Settings = {
  renderDistance: RENDER_DISTANCE_DEFAULT,
  blockSeams: false,
  alternatingColors: false,
  volume: 0.8,
  mouseSensitivity: 1,
};

export const INITIAL_STATE: GameState = {
  place: 'world',
  tool: 'terrain',
  buildTool: 'terrain',
  studioTool: 'brick',
  tileMode: false,
  picker: null,
  pointerLocked: false,
  readOnly: false,
  part: null,
  rot: ROT_IDENTITY,
  color: DEFAULT_COLOR,
  snap: SNAP_AUTO,
  recentParts: [],
  remoteObject: null,
  settings: DEFAULT_SETTINGS,
};

// ---- Selectors ----

/** The tool that gets the mouse buttons. Remote control has no tool (REM-04). */
export const activeTool = (state: GameState): ToolId | null =>
  state.place === 'world' ? state.tool : state.place === 'studio' ? state.studioTool : null;

/** UI-08: movement, tools and remote control get input only when this is true. */
export const acceptsGameInput = (state: GameState): boolean =>
  state.pointerLocked && state.picker === null;

/** True when a click can change the world. */
export const canBuild = (state: GameState): boolean => acceptsGameInput(state) && !state.readOnly;

/** For the input module: the browser gave or took the mouse (CAM-05, B-04). */
export const setPointerLocked = (state: GameState, pointerLocked: boolean): GameState =>
  state.pointerLocked === pointerLocked ? state : { ...state, pointerLocked };

/** For the save module: a different tab has the world (B-06). */
export const setReadOnly = (state: GameState, readOnly: boolean): GameState =>
  state.readOnly === readOnly ? state : { ...state, readOnly };

// ---- Tools (G-08) ----

/**
 * The player pushed the key of a tool.
 * World: T starts Terrain, and T again sets tile mode (TER-01). F starts Brick.
 * P and R start Paint and Delete, and the same key again goes back to the last
 * build tool. Studio: F and R select place and remove. Remote control and an open
 * picker ignore the keys (REM-04, UI-08).
 */
export const pressTool = (state: GameState, tool: ToolId): GameState => {
  if (state.picker !== null || state.place === 'remote') return state;
  if (state.place === 'studio') {
    if (tool === 'brick') return { ...state, studioTool: 'brick' };
    if (tool === 'delete') {
      return { ...state, studioTool: state.studioTool === 'delete' ? 'brick' : 'delete' };
    }
    return state;
  }
  if (tool === 'terrain' || tool === 'brick') {
    if (tool === 'terrain' && state.tool === 'terrain') {
      return { ...state, tileMode: !state.tileMode };
    }
    return { ...state, tool, buildTool: tool };
  }
  return { ...state, tool: state.tool === tool ? state.buildTool : tool };
};

// ---- Pickers (CAT-05, COL-03, UI-08) ----

/** The key of a picker opens it, and the same key closes it (B-04). */
export const togglePicker = (state: GameState, picker: PickerId): GameState => {
  if (state.place === 'remote') return state;
  return { ...state, picker: state.picker === picker ? null : picker };
};

export const closePicker = (state: GameState): GameState =>
  state.picker === null ? state : { ...state, picker: null };

/** CAT-05: a click on a brick selects it, starts the Brick tool and closes the picker. */
export const choosePart = (state: GameState, part: PartId): GameState => ({
  ...state,
  part,
  picker: null,
  tool: state.place === 'world' ? 'brick' : state.tool,
  buildTool: state.place === 'world' ? 'brick' : state.buildTool,
  studioTool: state.place === 'studio' ? 'brick' : state.studioTool,
  recentParts: [part, ...state.recentParts.filter((id) => id !== part)].slice(
    0,
    RECENT_BRICK_COUNT,
  ),
});

/** COL-03: a click on a color selects it and closes the picker. */
export const chooseColor = (state: GameState, color: ColorId): GameState =>
  isColorId(color) ? { ...state, color, picker: null } : state;

// ---- Held brick (PRT-05, PRT-06) and snap distance (SNP-10, SNP-11) ----

/** Turns the held brick about an axis of the frame that it joins. */
export const turnHeld = (state: GameState, axis: Axis, quarterTurns: number): GameState => ({
  ...state,
  rot: rotTurn(state.rot, axis, quarterTurns),
});

const clampSnap = (studs: number): number => {
  const stepped = Math.round(studs / SNAP_KEY_STEP_STUDS) * SNAP_KEY_STEP_STUDS;
  return Math.min(SNAP_DISTANCE_MAX_STUDS, Math.max(SNAP_DISTANCE_MIN_STUDS, stepped));
};

/**
 * Changes the manual snap distance. From automatic snap, the change starts at
 * `autoDistanceStuds`: the distance at which the brick is now.
 */
export const stepSnap = (
  state: GameState,
  deltaStuds: number,
  autoDistanceStuds: number,
): GameState => {
  const from = state.snap.kind === 'manual' ? state.snap.distanceStuds : autoDistanceStuds;
  return { ...state, snap: { kind: 'manual', distanceStuds: clampSnap(from + deltaStuds) } };
};

export const snapAuto = (state: GameState): GameState => ({ ...state, snap: SNAP_AUTO });

// ---- Places (OBJ-02, G-09, REM-01, REM-09) ----

/** G-09: the key O opens and leaves the studio. The build stays. */
export const toggleStudio = (state: GameState): GameState => {
  if (state.place === 'remote') return state;
  return { ...state, place: state.place === 'studio' ? 'world' : 'studio', picker: null };
};

/** REM-01: remote control starts only in the world. */
export const enterRemote = (state: GameState, object: ObjectId): GameState =>
  state.place === 'world' && state.picker === null
    ? { ...state, place: 'remote', remoteObject: object }
    : state;

export const leaveRemote = (state: GameState): GameState =>
  state.place === 'remote' ? { ...state, place: 'world', remoteObject: null } : state;

// ---- Settings and saved preferences (G-24) ----

const clamp = (value: number, min: number, max: number): number =>
  Math.min(max, Math.max(min, value));

export const changeSettings = (state: GameState, change: Partial<Settings>): GameState => {
  const next = { ...state.settings, ...change };
  return {
    ...state,
    settings: {
      ...next,
      renderDistance: clamp(
        Math.round(next.renderDistance),
        RENDER_DISTANCE_MIN,
        RENDER_DISTANCE_MAX,
      ),
      volume: clamp(next.volume, 0, 1),
      mouseSensitivity: clamp(next.mouseSensitivity, 0.1, 4),
    },
  };
};

/**
 * G-24: what the game keeps across restarts and across worlds. It is not in the world
 * file. The save module stores it in the browser.
 */
export interface Preferences {
  readonly settings: Settings;
  readonly tool: ToolId;
  readonly buildTool: BuildToolId;
  readonly tileMode: boolean;
  readonly part: PartId | null;
  readonly color: ColorId;
  readonly recentParts: readonly PartId[];
}

export const preferencesOf = (state: GameState): Preferences => ({
  settings: state.settings,
  tool: state.tool,
  buildTool: state.buildTool,
  tileMode: state.tileMode,
  part: state.part,
  color: state.color,
  recentParts: state.recentParts,
});

const TOOLS: readonly ToolId[] = ['terrain', 'brick', 'paint', 'delete'];
const oneOf = <T>(value: unknown, list: readonly T[], fallback: T): T =>
  list.includes(value as T) ? (value as T) : fallback;
const numberOr = (value: unknown, fallback: number): number =>
  typeof value === 'number' && Number.isFinite(value) ? value : fallback;

/**
 * Puts stored preferences into the state. `data` comes from browser storage, so each
 * value is examined. `hasPart` says if the brick pack contains a part id.
 */
export const applyPreferences = (
  state: GameState,
  data: unknown,
  hasPart: (id: PartId) => boolean,
): GameState => {
  if (typeof data !== 'object' || data === null) return state;
  const prefs = data as Partial<Record<keyof Preferences, unknown>>;
  const stored = (prefs.settings ?? {}) as Partial<Record<keyof Settings, unknown>>;
  const strings = (value: unknown): string[] =>
    Array.isArray(value)
      ? value.filter((id): id is string => typeof id === 'string' && hasPart(id))
      : [];
  const withSettings = changeSettings(state, {
    renderDistance: numberOr(stored.renderDistance, state.settings.renderDistance),
    blockSeams: stored.blockSeams === true,
    alternatingColors: stored.alternatingColors === true,
    volume: numberOr(stored.volume, state.settings.volume),
    mouseSensitivity: numberOr(stored.mouseSensitivity, state.settings.mouseSensitivity),
  });
  return {
    ...withSettings,
    tool: oneOf(prefs.tool, TOOLS, state.tool),
    buildTool: oneOf<BuildToolId>(prefs.buildTool, ['terrain', 'brick'], state.buildTool),
    tileMode: prefs.tileMode === true,
    part: typeof prefs.part === 'string' && hasPart(prefs.part) ? prefs.part : state.part,
    color: isColorId(prefs.color) ? prefs.color : state.color,
    recentParts: strings(prefs.recentParts).slice(0, RECENT_BRICK_COUNT),
  };
};

// ---- Store ----

export type StateListener<T> = (state: T, previous: T) => void;

/** Holds the state and tells listeners about each change. */
export class Store<T> {
  private readonly listeners = new Set<StateListener<T>>();

  constructor(private state: T) {}

  get(): T {
    return this.state;
  }

  /** `change` gets the state and returns the new one. The same object means "no change". */
  update(change: (state: T) => T): void {
    const previous = this.state;
    const next = change(previous);
    if (next === previous) return;
    this.state = next;
    for (const listener of [...this.listeners]) listener(next, previous);
  }

  subscribe(listener: StateListener<T>): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }
}
