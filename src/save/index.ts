/**
 * STUB. The thread "Save" replaces this file with the real module.
 * Keep the exported names and their types: src/app/main.ts imports them.
 */
import type { SaveDeps } from '@core/game';
import type { SaveService } from '@core/save';

/** Stores nothing. Each start is a new world with a random seed (G-06). */
export const createSaveService = ({ terrain }: SaveDeps): SaveService => {
  const newWorld = (): Promise<void> => {
    terrain.reset(crypto.getRandomValues(new Uint32Array(1))[0]!, { chunks: [] });
    return Promise.resolve();
  };
  return {
    status: 'idle',
    start: newWorld,
    flush: () => Promise.resolve(),
    downloadWorld: () => Promise.resolve(),
    openWorld: () => Promise.resolve(),
    newWorld,
    loadPreferences: () => null,
    storePreferences: () => {},
  };
};
