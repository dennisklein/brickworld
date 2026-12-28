/**
 * Dev mode with fixtures: `npm run dev`, then open the page with "?fixtures".
 * It gives the game the fixture bricks and a flat terrain, so each thread can see
 * and try its module before the real brick pack and terrain exist.
 *
 * This is the only file in src/ that imports fixtures. main.ts loads it only in dev
 * mode, so a production build does not contain it.
 */
import type { Game } from '@core/game';
import type { BrickPack } from '@core/pack';
import type { Terrain } from '@core/terrain';
import { GROUND_LEVEL_PLATES, PLATE, STUD } from '@core/units';
import { FRAME_WORLD } from '@core/world';
import { FIXTURE, createFixturePack } from '@fixtures/bricks';
import { FlatTerrain } from '@fixtures/flat-terrain';

export const createPack = (): BrickPack => createFixturePack();
export const createTerrain = (): Terrain => new FlatTerrain();

/** Puts a few connected bricks in front of the start point. */
export const populate = ({ world, store }: Game): void => {
  const ground = GROUND_LEVEL_PLATES * PLATE;
  const z = -12 * STUD;
  const bricks = [
    { part: FIXTURE.brick2x4, color: 0, pos: [0, ground + 24, z], rot: 0 },
    { part: FIXTURE.brick2x4, color: 3, pos: [40, ground + 48, z], rot: 0 },
    { part: FIXTURE.plate2x2, color: 1, pos: [-20, ground + 32, z], rot: 0 },
    { part: FIXTURE.jumper1x2, color: 4, pos: [60, ground + 56, z - 10], rot: 0 },
    { part: FIXTURE.round1x1, color: 10, pos: [60, ground + 80, z - 10], rot: 0 },
    { part: FIXTURE.sideStud1x1, color: 2, pos: [-30, ground + 56, z + 10], rot: 0 },
    { part: FIXTURE.tile1x2, color: 9, pos: [-60, ground + 8, z + 50], rot: 1 },
  ] as const;
  for (const brick of bricks) world.addBrick({ ...brick, frame: FRAME_WORLD });
  store.update((state) => ({ ...state, part: state.part ?? FIXTURE.brick2x4 }));
};
