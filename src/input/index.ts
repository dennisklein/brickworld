/**
 * STUB. The thread "Camera and UI" replaces this file with the real module.
 * Keep the exported names and their types: src/app/main.ts imports them.
 */
import { Emitter } from '@core/events';
import type { InputDeps } from '@core/game';
import { BINDINGS, type Input, type InputEvents } from '@core/input';

/** Sends no actions. */
export const createInput = (_deps: InputDeps): Input => ({
  events: new Emitter<InputEvents>(),
  held: () => false,
  fast: false,
  takeLook: () => ({ dx: 0, dy: 0 }),
  capturePointer: () => Promise.resolve(false),
  releasePointer: () => {},
  keyLabel: (action) => BINDINGS[action][0] ?? '',
});
