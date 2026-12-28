import { describe, expect, it } from 'vitest';
import { AXIS_PY } from './rot';
import {
  type GameState,
  INITIAL_STATE,
  Store,
  acceptsGameInput,
  activeTool,
  applyPreferences,
  changeSettings,
  choosePart,
  enterRemote,
  leaveRemote,
  preferencesOf,
  pressTool,
  snapAuto,
  stepSnap,
  togglePicker,
  toggleStudio,
  turnHeld,
} from './state';

const press = (state: GameState, ...tools: Parameters<typeof pressTool>[1][]): GameState =>
  tools.reduce(pressTool, state);

describe('tools (G-08)', () => {
  it('starts each tool from each other tool with one key', () => {
    for (const from of ['terrain', 'brick', 'paint', 'delete'] as const) {
      const state = { ...INITIAL_STATE, tool: from };
      for (const to of ['terrain', 'brick', 'paint', 'delete'] as const) {
        if (from !== to) expect(pressTool(state, to).tool).toBe(to);
      }
    }
  });

  it('sets tile mode with T again, only in the Terrain tool (TER-01)', () => {
    const brick = press(INITIAL_STATE, 'brick');
    expect(press(brick, 'terrain').tileMode).toBe(false);
    expect(press(brick, 'terrain', 'terrain').tileMode).toBe(true);
    expect(press(brick, 'terrain', 'terrain', 'terrain').tileMode).toBe(false);
  });

  it('goes back to the last build tool with P or R again', () => {
    expect(press(INITIAL_STATE, 'brick', 'paint', 'paint').tool).toBe('brick');
    expect(press(INITIAL_STATE, 'terrain', 'delete', 'delete').tool).toBe('terrain');
    expect(press(INITIAL_STATE, 'brick', 'paint', 'delete', 'delete').tool).toBe('brick');
  });

  it('has only place and remove in the studio (OBJ-07)', () => {
    const studio = toggleStudio(press(INITIAL_STATE, 'paint'));
    expect(activeTool(studio)).toBe('brick');
    expect(activeTool(press(studio, 'paint'))).toBe('brick');
    expect(activeTool(press(studio, 'terrain'))).toBe('brick');
    expect(activeTool(press(studio, 'delete'))).toBe('delete');
    expect(activeTool(press(studio, 'delete', 'delete'))).toBe('brick');
    // The tool of the world is there again after the studio.
    expect(activeTool(toggleStudio(press(studio, 'delete')))).toBe('paint');
  });

  it('ignores tool keys during remote control and in a picker (REM-04, UI-08)', () => {
    const remote = enterRemote(INITIAL_STATE, 5);
    expect(activeTool(remote)).toBeNull();
    expect(pressTool(remote, 'brick')).toBe(remote);
    expect(togglePicker(remote, 'brick')).toBe(remote);
    expect(toggleStudio(remote)).toBe(remote);
    const picker = togglePicker(INITIAL_STATE, 'color');
    expect(pressTool(picker, 'brick')).toBe(picker);
  });
});

describe('pickers', () => {
  it('opens and closes with the same key and stops game input (UI-08, B-04)', () => {
    const locked = { ...INITIAL_STATE, pointerLocked: true };
    const open = togglePicker(locked, 'brick');
    expect(acceptsGameInput(locked)).toBe(true);
    expect(acceptsGameInput(open)).toBe(false);
    expect(togglePicker(open, 'brick').picker).toBeNull();
    expect(togglePicker(open, 'color').picker).toBe('color');
  });

  it('selects a brick, starts the Brick tool and keeps the last 8 bricks (CAT-05, G-18)', () => {
    let state = togglePicker(press(INITIAL_STATE, 'paint'), 'brick');
    for (let i = 0; i < 10; i++) state = choosePart(state, `part-${i}`);
    state = choosePart(state, 'part-5');
    expect(state).toMatchObject({ part: 'part-5', picker: null, tool: 'brick' });
    expect(state.recentParts).toEqual([
      'part-5',
      'part-9',
      'part-8',
      'part-7',
      'part-6',
      'part-4',
      'part-3',
      'part-2',
    ]);
  });
});

describe('held brick and snap distance', () => {
  it('turns the held brick in 90 degree steps (PRT-05)', () => {
    const turned = turnHeld(INITIAL_STATE, AXIS_PY, 1);
    expect(turned.rot).toBe(1);
    expect(turnHeld(turned, AXIS_PY, -1).rot).toBe(0);
  });

  it('keeps the manual distance from 0.5 to 64 studs in steps of 0.25 (SNP-10)', () => {
    const manual = stepSnap(INITIAL_STATE, 0.5, 6.1);
    expect(manual.snap).toEqual({ kind: 'manual', distanceStuds: 6.5 });
    expect(stepSnap(manual, -100, 0).snap).toEqual({ kind: 'manual', distanceStuds: 0.5 });
    expect(stepSnap(manual, 100, 0).snap).toEqual({ kind: 'manual', distanceStuds: 64 });
    expect(snapAuto(manual).snap).toEqual({ kind: 'auto' });
  });
});

describe('places', () => {
  it('goes to remote control from the world and back (REM-01, REM-09)', () => {
    const remote = enterRemote(INITIAL_STATE, 7);
    expect(remote).toMatchObject({ place: 'remote', remoteObject: 7 });
    expect(leaveRemote(remote)).toMatchObject({ place: 'world', remoteObject: null });
    const studio = toggleStudio(INITIAL_STATE);
    expect(enterRemote(studio, 7)).toBe(studio);
  });
});

describe('preferences (G-24)', () => {
  const has = (id: string): boolean => id.startsWith('part-');

  it('keeps settings, tool, color and brick', () => {
    let state = changeSettings(INITIAL_STATE, { renderDistance: 12, blockSeams: true });
    state = choosePart(press(state, 'terrain', 'terrain'), 'part-1');
    state = { ...state, color: 9 };
    const stored: unknown = JSON.parse(JSON.stringify(preferencesOf(state)));
    const loaded = applyPreferences(INITIAL_STATE, stored, has);
    expect(preferencesOf(loaded)).toEqual(preferencesOf(state));
  });

  it('does not trust stored data', () => {
    const bad = {
      settings: { renderDistance: 900, volume: 'loud', mouseSensitivity: -3 },
      tool: 'hammer',
      part: 'gone',
      color: 99,
      recentParts: ['part-1', 'gone', 5],
    };
    const loaded = applyPreferences(INITIAL_STATE, bad, has);
    expect(loaded.settings).toMatchObject({
      renderDistance: 16,
      volume: 0.8,
      mouseSensitivity: 0.1,
    });
    expect(loaded).toMatchObject({
      tool: 'terrain',
      part: null,
      color: 0,
      recentParts: ['part-1'],
    });
    expect(applyPreferences(INITIAL_STATE, 'broken', has)).toBe(INITIAL_STATE);
  });
});

describe('Store', () => {
  it('tells listeners about changes only', () => {
    const store = new Store(INITIAL_STATE);
    const seen: string[] = [];
    const stop = store.subscribe((state, previous) => seen.push(`${previous.tool}>${state.tool}`));
    store.update((state) => pressTool(state, 'brick'));
    store.update((state) => state);
    stop();
    store.update((state) => pressTool(state, 'paint'));
    expect(seen).toEqual(['terrain>brick']);
    expect(store.get().tool).toBe('paint');
  });
});
