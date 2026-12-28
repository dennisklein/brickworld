/**
 * STUB. The thread "Terrain" replaces this file with the real module.
 * Keep the exported names and their types: src/app/main.ts imports them.
 */
import { Emitter } from '@core/events';
import type { FeatureFactory, TerrainDeps } from '@core/game';
import { BLOCK_EMPTY, type Terrain, type TerrainEvents } from '@core/terrain';
import { GROUND_LEVEL_PLATES, PLATE } from '@core/units';

/** An empty world: no blocks at all. */
export const createTerrain = (_deps: TerrainDeps): Terrain => {
  const events = new Emitter<TerrainEvents>();
  let seed = 0;
  return {
    events,
    get seed() {
      return seed;
    },
    chunkCount: 0,
    startPoint: [0, (GROUND_LEVEL_PLATES + 12) * PLATE, 0],
    block: () => BLOCK_EMPTY,
    setBlocks: () => {},
    raycast: () => null,
    boxHitsTerrain: () => false,
    connectors: () => [],
    update: () => {},
    exportEdits: () => ({ chunks: [] }),
    reset: (nextSeed) => {
      seed = nextSeed;
      events.emit('reset', undefined);
    },
  };
};

/** The Terrain tool (TER-01 to TER-10). It registers at `game.tools`. */
export const createTerrainTool: FeatureFactory = () => ({});
