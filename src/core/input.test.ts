import { describe, expect, it } from 'vitest';
import { ACTIONS, BINDINGS, actionsOf } from './input';

describe('bindings', () => {
  it('gives each action a key', () => {
    for (const action of ACTIONS) expect(BINDINGS[action].length).toBeGreaterThan(0);
  });

  it('never uses Ctrl, Alt, the Meta key or a browser key (B-03, B-05)', () => {
    const all = Object.values(BINDINGS).flat();
    expect(all.filter((code) => /^(Control|Alt|Meta|OS|F\d+|Tab)/.test(code))).toEqual([]);
  });

  it('shares a key only where the context selects the action', () => {
    const shared = [...new Set(Object.values(BINDINGS).flat())]
      .map((binding) => actionsOf(binding))
      .filter((actions) => actions.length > 1);
    // Shift flies down, and during a terrain drag it sets the box height (B-03, TER-08).
    expect(shared).toEqual([
      ['moveDown', 'boxHeight'],
      ['moveDown', 'boxHeight'],
    ]);
  });
});
