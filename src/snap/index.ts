/**
 * STUB. The thread "Snap engine" replaces this file with the real module.
 * Keep the exported names and their types: src/app/main.ts imports them.
 */
import type { SnapDeps } from '@core/game';
import { FRAME_STUDIO, FRAME_WORLD } from '@core/world';
import type { SnapEngine } from '@core/snap';

/** Finds no connection and hits nothing. */
export const createSnapEngine = (_deps: SnapDeps): SnapEngine => ({
  solve: (request) => ({
    status: 'no-connection',
    pose: {
      frame: request.space === 'studio' ? FRAME_STUDIO : FRAME_WORLD,
      pos: request.ray.origin.map(Math.round) as [number, number, number],
      rot: request.rot,
    },
    contacts: 0,
  }),
  raycast: () => null,
  boxHitsBrick: () => false,
});
