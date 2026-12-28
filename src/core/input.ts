/**
 * Input actions and their keys. src/input implements the `Input` interface.
 *
 * Game code never reads keys. It reads actions, so each key is defined only here.
 *
 * Rules for the implementation:
 * - B-08: a key is a `KeyboardEvent.code`, the position of the key, not its letter.
 * - B-03: the game never uses Ctrl or Alt.
 * - CAM-05: the click that captures the mouse is not an action.
 * - CAM-06: when the page loses the focus, each held action gets a 'release'.
 * - B-10: in the game area, the context menu, the middle-button scroll and the page
 *   scroll of Space and the arrow keys are off.
 * - B-04: the browser owns Esc. When the browser frees the mouse, the implementation
 *   sends 'cancel' and sets `pointerLocked` in the game state to false.
 */
import type { Emitter } from './events';

export const ACTIONS = [
  // Flight of the camera and of a controlled object (CAM-01, REM-06, B-03).
  'moveForward',
  'moveBack',
  'moveLeft',
  'moveRight',
  'moveUp',
  'moveDown',
  // Mouse buttons. Their effect depends on the tool.
  'primary',
  'secondary',
  // Tools (G-08) and pickers (CAT-05, COL-03).
  'toolTerrain',
  'toolBrick',
  'toolPaint',
  'toolDelete',
  'pickBrick',
  'pickColor',
  // Held brick (PRT-05, PRT-06) and snap distance (SNP-10, SNP-11).
  'rotateLeft',
  'rotateRight',
  'tiltForward',
  'tiltBack',
  'snapNearer',
  'snapFarther',
  'snapAuto',
  // TER-08: hold during a terrain drag to set the height of the box.
  'boxHeight',
  // Studio and remote control (OBJ-02, OBJ-09, REM-01, G-27, G-26) and G-28.
  'studio',
  'confirm',
  'remote',
  'park',
  'removeObject',
  'home',
  // CAM-08, B-04.
  'cancel',
] as const;
export type Action = (typeof ACTIONS)[number];

/** A `KeyboardEvent.code`, a mouse button or a wheel direction. */
export type Binding = string;
export const MOUSE_LEFT: Binding = 'Mouse0';
export const MOUSE_MIDDLE: Binding = 'Mouse1';
export const MOUSE_RIGHT: Binding = 'Mouse2';
export const WHEEL_UP: Binding = 'WheelUp';
export const WHEEL_DOWN: Binding = 'WheelDown';

/**
 * The keys of each action. The player cannot change them (G-25).
 * Some keys have two actions, for example Shift. The context selects the effect.
 */
export const BINDINGS: Readonly<Record<Action, readonly Binding[]>> = {
  moveForward: ['KeyW'],
  moveBack: ['KeyS'],
  moveLeft: ['KeyA'],
  moveRight: ['KeyD'],
  moveUp: ['Space'],
  moveDown: ['ShiftLeft', 'ShiftRight'],
  primary: [MOUSE_LEFT],
  secondary: [MOUSE_RIGHT],
  toolTerrain: ['KeyT'],
  toolBrick: ['KeyF'],
  toolPaint: ['KeyP'],
  toolDelete: ['KeyR'],
  pickBrick: ['KeyX'],
  pickColor: ['KeyC'],
  rotateLeft: ['KeyQ', 'ArrowLeft'],
  rotateRight: ['KeyE', 'ArrowRight'],
  tiltForward: ['ArrowUp'],
  tiltBack: ['ArrowDown'],
  snapNearer: ['BracketLeft', WHEEL_DOWN],
  snapFarther: ['BracketRight', WHEEL_UP],
  snapAuto: ['Digit0', MOUSE_MIDDLE],
  boxHeight: ['ShiftLeft', 'ShiftRight'],
  studio: ['KeyO'],
  confirm: ['Enter'],
  remote: ['KeyJ'],
  park: ['KeyG'],
  removeObject: ['Delete', 'Backspace'],
  home: ['KeyH'],
  cancel: ['Escape'],
};

/** All actions of a key, mouse button or wheel direction. */
export const actionsOf = (binding: Binding): Action[] =>
  ACTIONS.filter((action) => BINDINGS[action].includes(binding));

export interface ActionEvent {
  readonly action: Action;
  /** A wheel step sends only 'press'. */
  readonly phase: 'press' | 'release';
  /** SNP-10: a wheel step is 0.5 studs and a key step is 0.25 studs. */
  readonly source: 'key' | 'mouse' | 'wheel';
}

export interface InputEvents {
  action: ActionEvent;
}

export interface Input {
  readonly events: Emitter<InputEvents>;
  /** True while a key or button of the action is down. */
  held(action: Action): boolean;
  /** G-23: true after two quick pushes of the forward key, while it is held. */
  readonly fast: boolean;
  /**
   * The mouse movement since the last call, in CSS pixels. Positive dx is to the right
   * and positive dy is down. It is 0 while the mouse is not captured.
   */
  takeLook(): { readonly dx: number; readonly dy: number };
  /** G-15: captures the mouse. It gives false if the browser refuses. */
  capturePointer(): Promise<boolean>;
  releasePointer(): void;
  /** UI-06, B-08: the text on the key of this action for the keyboard of the player. */
  keyLabel(action: Action): string;
}
