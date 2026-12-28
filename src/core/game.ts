/**
 * The parts of the running game and the order in which src/app/main.ts makes them.
 *
 * Each module exports one factory from its index.ts. A factory gets the parts that
 * exist before it. The type of its parameter says which ones, so the compiler
 * examines the order. Parts that a module needs only later, at run time, come from
 * the full `Game` that feature modules get.
 */
import type { CameraRig } from './camera';
import type { Input } from './input';
import type { BrickPack } from './pack';
import type { RenderHost } from './render';
import type { SaveService } from './save';
import type { SnapEngine } from './snap';
import type { GameState, Store } from './state';
import type { Terrain } from './terrain';
import type { ToolHost } from './tools';
import type { UiHost } from './ui';
import type { World } from './world';

export interface Game {
  /** Tools, modes and settings. */
  readonly store: Store<GameState>;
  /** Bricks, objects and the studio build. */
  readonly world: World;
  readonly pack: BrickPack;
  readonly terrain: Terrain;
  readonly snap: SnapEngine;
  readonly input: Input;
  readonly camera: CameraRig;
  readonly render: RenderHost;
  readonly tools: ToolHost;
  readonly save: SaveService;
  readonly ui: UiHost;
  /** The canvas of the game. */
  readonly canvas: HTMLCanvasElement;
  /** The element for the UI layer, above the canvas. */
  readonly uiRoot: HTMLElement;
}

/** What each factory gets. The order of this list is the order of creation. */
export type PackDeps = Record<never, never>;
export type TerrainDeps = Pick<Game, 'store' | 'world' | 'pack'>;
export type SnapDeps = Pick<Game, 'world' | 'pack' | 'terrain'>;
export type InputDeps = Pick<Game, 'store' | 'canvas'>;
export type CameraDeps = Pick<Game, 'store' | 'input' | 'terrain'>;
export type RenderDeps = Pick<Game, 'store' | 'world' | 'pack' | 'camera' | 'canvas'>;
export type SaveDeps = Pick<Game, 'store' | 'world' | 'pack' | 'terrain' | 'camera'>;
export type UiDeps = Pick<
  Game,
  | 'store'
  | 'world'
  | 'pack'
  | 'terrain'
  | 'input'
  | 'camera'
  | 'render'
  | 'tools'
  | 'save'
  | 'uiRoot'
>;

/**
 * A feature module: a part of the game that only adds behavior, such as a tool, the
 * studio or the sound. It gets the full game.
 */
export interface Feature {
  /** Each frame, after the input and before the camera. `dt` is in seconds. */
  update?(dt: number): void;
}
export type FeatureFactory = (game: Game) => Feature;

/**
 * B-09: the start screen opens before all other parts, so the player sees it while
 * the brick pack loads. `ready` comes when the game runs.
 */
export interface StartScreen {
  ready(game: Game): Feature;
}
