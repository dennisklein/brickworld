import { describe, expect, it } from 'vitest';
import { QUAT_IDENTITY } from './math';
import { type BrickInit, FRAME_STUDIO, FRAME_WORLD, World, type WorldEvents } from './world';

const init = (overrides: Partial<BrickInit> = {}): BrickInit => ({
  part: 'fixture:brick-2x4',
  color: 0,
  pos: [0, 24, 0],
  rot: 0,
  frame: FRAME_WORLD,
  ...overrides,
});

const record = (world: World): string[] => {
  const log: string[] = [];
  const names: (keyof WorldEvents)[] = [
    'brickAdded',
    'brickRemoved',
    'brickPainted',
    'objectSpawned',
    'objectMoved',
    'objectRemoved',
    'loaded',
    'changed',
  ];
  for (const name of names) world.events.on(name, () => log.push(name));
  return log;
};

describe('World', () => {
  it('adds, paints and deletes bricks', () => {
    const world = new World();
    const log = record(world);
    const brick = world.addBrick(init());
    expect(world.brick(brick.id)).toBe(brick);
    expect(world.paintBrick(brick.id, 3).color).toBe(3);
    world.paintBrick(brick.id, 3);
    world.removeBrick(brick.id);
    expect(world.brick(brick.id)).toBeUndefined();
    expect(log).toEqual([
      'brickAdded',
      'changed',
      'brickPainted',
      'changed',
      'brickRemoved',
      'changed',
    ]);
  });

  it('refuses poses that are not exact', () => {
    const world = new World();
    expect(() => world.addBrick(init({ pos: [0.5, 0, 0] }))).toThrow(RangeError);
    expect(() => world.addBrick(init({ rot: 24 }))).toThrow(RangeError);
    expect(() => world.addBrick(init({ color: 11 }))).toThrow(RangeError);
    expect(() => world.addBrick(init({ frame: 7 }))).toThrow('Unknown frame');
    expect([...world.bricks()]).toEqual([]);
  });

  it('spawns the studio build as an object and keeps the arrangement (OBJ-09)', () => {
    const world = new World();
    const a = world.addBrick(init({ frame: FRAME_STUDIO }));
    const b = world.addBrick(init({ frame: FRAME_STUDIO, pos: [0, 48, 0], rot: 1 }));
    world.setStudioFront(1);
    const object = world.spawnStudio([200, 800, -400], QUAT_IDENTITY);
    expect(object.front).toBe(1);
    expect(world.frameSize(FRAME_STUDIO)).toBe(0);
    expect([...world.bricksIn(object.id)].map((brick) => brick.id)).toEqual([a.id, b.id]);
    expect(world.brick(b.id)).toMatchObject({ pos: [0, 48, 0], rot: 1, frame: object.id });
    expect(world.frameToWorld(object.id, [0, 48, 0])).toEqual([200, 848, -400]);
    expect(() => world.spawnStudio([0, 0, 0], QUAT_IDENTITY)).toThrow('no bricks');
  });

  it('lets a brick join an object and removes the object with its last brick (C-03)', () => {
    const world = new World();
    world.addBrick(init({ frame: FRAME_STUDIO }));
    const object = world.spawnStudio([0, 0, 0], QUAT_IDENTITY);
    const joined = world.addBrick(init({ frame: object.id, pos: [0, 48, 0] }));
    const log = record(world);
    for (const brick of [...world.bricksIn(object.id)]) world.removeBrick(brick.id);
    expect(world.brick(joined.id)).toBeUndefined();
    expect(world.object(object.id)).toBeUndefined();
    expect(log.filter((name) => name === 'objectRemoved')).toHaveLength(1);
  });

  it('removes a full object (G-26)', () => {
    const world = new World();
    world.addBrick(init({ frame: FRAME_STUDIO }));
    world.addBrick(init({ frame: FRAME_STUDIO, pos: [0, 48, 0] }));
    const object = world.spawnStudio([0, 0, 0], QUAT_IDENTITY);
    const reasons: string[] = [];
    world.events.on('brickRemoved', ({ reason }) => reasons.push(reason));
    world.removeObject(object.id);
    expect(reasons).toEqual(['object', 'object']);
    expect([...world.bricks()]).toEqual([]);
    expect([...world.objects()]).toEqual([]);
  });

  it('keeps changes to scenery when a chunk loads again (WLD-05)', () => {
    const world = new World();
    const scenery = { part: 'fixture:brick-1x1', color: 2, pos: [10, 776, 10], rot: 0 } as const;
    const tree = world.addScenery('0,0,0', scenery)!;
    const bush = world.addScenery('0,0,1', scenery)!;
    expect(world.addScenery('0,0,0', scenery)).toBeNull();
    expect(world.counts).toEqual({ player: 0, scenery: 2 });

    const log = record(world);
    world.paintBrick(tree.id, 4);
    world.removeBrick(bush.id);
    world.unloadScenery(tree.id);
    expect(log.filter((name) => name === 'changed')).toHaveLength(2);

    expect(world.addScenery('0,0,0', scenery)?.color).toBe(4);
    expect(world.addScenery('0,0,1', scenery)).toBeNull();
    expect(world.snapshot().bricks).toEqual([]);
  });

  it('saves and loads all data of the player', () => {
    const world = new World();
    world.addBrick(init());
    world.addBrick(init({ frame: FRAME_STUDIO }));
    const object = world.spawnStudio([1.5, 2.5, 3.5], [0, 0.6, 0, 0.8]);
    world.addBrick(init({ frame: FRAME_STUDIO, color: 10 }));
    world.setStudioFront(3);
    const tree = world.addScenery('k', {
      part: 'fixture:brick-1x1',
      color: 2,
      pos: [0, 0, 0],
      rot: 0,
    })!;
    world.removeBrick(tree.id);

    const snapshot = JSON.parse(JSON.stringify(world.snapshot())) as ReturnType<World['snapshot']>;
    const copy = new World();
    const log = record(copy);
    copy.load(snapshot);
    expect(log).toEqual(['loaded']);
    expect(copy.snapshot()).toEqual(world.snapshot());
    expect(copy.object(object.id)?.quat).toEqual([0, 0.6, 0, 0.8]);
    expect(copy.studioFront).toBe(3);
    expect(
      copy.addScenery('k', { part: 'fixture:brick-1x1', color: 2, pos: [0, 0, 0], rot: 0 }),
    ).toBeNull();
    // New ids do not collide with loaded ids.
    const next = copy.addBrick(init());
    expect(snapshot.bricks.some((brick) => brick.id === next.id)).toBe(false);
  });

  it('empties the studio only on discard (G-09)', () => {
    const world = new World();
    world.addBrick(init());
    world.addBrick(init({ frame: FRAME_STUDIO }));
    world.setStudioFront(2);
    world.discardStudio();
    expect(world.frameSize(FRAME_STUDIO)).toBe(0);
    expect(world.studioFront).toBe(0);
    expect(world.counts.player).toBe(1);
  });
});
