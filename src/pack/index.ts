/**
 * STUB. The thread "Brick pack" replaces this file with the real module.
 * Keep the exported names and their types: src/app/main.ts imports them.
 */
import type { BrickPack } from '@core/pack';

/**
 * Loads the brick pack from `baseUrl + "pack/"`. Until the real pack exists, the
 * catalog is empty. The game never shows a substitute for a brick (GEN-02).
 */
export const loadBrickPack = (_baseUrl: string): Promise<BrickPack> =>
  Promise.resolve({
    bricks: [],
    brick: (id) => {
      throw new Error(`Unknown part ${id}`);
    },
    has: () => false,
    geometry: (id) => {
      throw new Error(`Unknown part ${id}`);
    },
    thumbnail: () => null,
    credits: [],
  });
