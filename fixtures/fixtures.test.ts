import { describe, expect, it } from 'vitest';
import { normalize } from '@core/math';
import { validatePack } from '@core/pack';
import { AXIS_NY, AXIS_PX, AXIS_PY } from '@core/rot';
import { nearestHit } from '@core/snap';
import { blockIsTile, cellBox, makeBlock } from '@core/terrain';
import { FIXTURE, createFixturePack } from './bricks';
import { FlatTerrain } from './flat-terrain';

describe('fixture pack', () => {
  const pack = createFixturePack();

  it('follows the brick pack contract', () => {
    expect(validatePack(pack)).toEqual([]);
    expect(pack.bricks.every((def) => def.id.startsWith('fixture:'))).toBe(true);
  });

  it('has the connector cases that the snap engine must handle', () => {
    const kinds = (id: string): string =>
      pack
        .brick(id)
        .connectors.map((c) => c.kind[0])
        .join('');
    expect(kinds(FIXTURE.brick2x4)).toBe('ssssssss' + 'ssssssss' + 'tststs');
    expect(kinds(FIXTURE.tile1x2)).toBe('ss');
    expect(kinds(FIXTURE.round1x1)).toBe('sst');
    expect(pack.brick(FIXTURE.jumper1x2).connectors[0]).toEqual({
      kind: 'stud',
      pos: [0, 0, 0],
      dir: 2,
    });
    expect(pack.brick(FIXTURE.sideStud1x1).connectors.map((c) => c.dir)).toEqual([2, 4, 3]);
  });

  it('gives a simple shape without studs for far away (VIS-07)', () => {
    const full = pack.geometry(FIXTURE.brick2x4, 0);
    const simple = pack.geometry(FIXTURE.brick2x4, 1);
    expect(simple.indices.length).toBe(36);
    expect(full.indices.length).toBeGreaterThan(simple.indices.length);
  });

  it('marks fixed colors in the tints (COL-07)', () => {
    const tints = pack.geometry(FIXTURE.tile1x2, 0).tints;
    const alphas = new Set(tints.filter((_, i) => i % 4 === 3));
    expect([...alphas].sort()).toEqual([0, 255]);
  });

  it('reports problems of a bad pack', () => {
    const bad = createFixturePack();
    const first = bad.bricks[0]!;
    (bad.bricks as unknown[])[0] = { ...first, connectors: [], collision: [] };
    expect(validatePack({ ...bad, brick: () => bad.bricks[0]! })[0]).toContain('no collision box');
  });
});

describe('FlatTerrain', () => {
  it('has flat ground with studs on top', () => {
    const terrain = new FlatTerrain(4);
    expect(terrain.block([0, 3, 0])).not.toBe(0);
    expect(terrain.block([0, 4, 0])).toBe(0);
    expect(terrain.block([0, -1, 0])).toBe(0);
    const found = terrain.connectors({ min: [0, 24, 0], max: [40, 40, 20] });
    expect(found).toEqual([
      { kind: 'stud', pos: [10, 32, 10], dir: AXIS_PY },
      { kind: 'stud', pos: [30, 32, 10], dir: AXIS_PY },
    ]);
  });

  it('has no stud on a tile and a socket below an overhang (SNP-02, WLD-08)', () => {
    const terrain = new FlatTerrain(4);
    terrain.setBlocks([{ cell: [0, 3, 0], value: makeBlock(5, true) }], 'place');
    terrain.setBlocks([{ cell: [5, 10, 5], value: makeBlock(5) }], 'place');
    expect(blockIsTile(terrain.block([0, 3, 0]))).toBe(true);
    expect(terrain.connectors(cellBox([0, 4, 0]))).toEqual([]);
    expect(terrain.connectors(cellBox([5, 10, 5]))).toEqual([
      { kind: 'stud', pos: [110, 88, 110], dir: AXIS_PY },
      { kind: 'socket', pos: [110, 80, 110], dir: AXIS_NY },
    ]);
  });

  it('finds the block and the face that a ray hits', () => {
    const terrain = new FlatTerrain(4);
    const down = terrain.raycast({ origin: [10, 100, 10], dir: [0, -1, 0] }, 1000);
    expect(down).toMatchObject({ cell: [0, 3, 0], face: AXIS_PY, distance: 68 });
    expect(terrain.raycast({ origin: [10, 100, 10], dir: [0, -1, 0] }, 60)).toBeNull();
    expect(terrain.raycast({ origin: [10, 100, 10], dir: [0, 1, 0] }, 1e6)).toBeNull();

    terrain.setBlocks([{ cell: [-3, 5, 0], value: makeBlock(0) }], 'place');
    const side = terrain.raycast({ origin: [90, 44, 10], dir: [-1, 0, 0] }, 1000);
    expect(side).toMatchObject({ cell: [-3, 5, 0], face: AXIS_PX, point: [-40, 44, 10] });

    const slanted = terrain.raycast({ origin: [10, 100, 10], dir: normalize([1, -1, 0]) }, 1000);
    expect(slanted?.cell).toEqual([3, 3, 0]);
    expect(nearestHit(slanted, null)?.kind).toBe('terrain');
  });

  it('knows if a box is free', () => {
    const terrain = new FlatTerrain(4);
    expect(terrain.boxHitsTerrain({ min: [0, 32, 0], max: [20, 56, 20] })).toBe(false);
    expect(terrain.boxHitsTerrain({ min: [0, 31, 0], max: [20, 56, 20] })).toBe(true);
  });

  it('exports and loads its changes', () => {
    const terrain = new FlatTerrain(4);
    terrain.setBlocks(
      [
        { cell: [-1, 3, 40], value: 0 },
        { cell: [33, 20, 2], value: makeBlock(9, true) },
      ],
      'dig',
    );
    const copy = new FlatTerrain(4);
    copy.reset(77, terrain.exportEdits());
    expect(copy.seed).toBe(77);
    expect(copy.block([-1, 3, 40])).toBe(0);
    expect(copy.block([33, 20, 2])).toBe(makeBlock(9, true));
    expect(copy.exportEdits()).toEqual(terrain.exportEdits());
  });
});
