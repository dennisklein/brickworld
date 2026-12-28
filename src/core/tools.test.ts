import { describe, expect, it } from 'vitest';
import { Emitter } from './events';
import type { Action, ActionEvent, Input, InputEvents } from './input';
import { INITIAL_STATE, Store } from './state';
import { type Tool, ToolHost } from './tools';

const setup = () => {
  const store = new Store({ ...INITIAL_STATE, pointerLocked: true });
  const events = new Emitter<InputEvents>();
  const host = new ToolHost(store, { events } as Input);
  const log: string[] = [];
  const tool = (id: Tool['id']): Tool => ({
    id,
    activate: () => log.push(`+${id}`),
    deactivate: () => log.push(`-${id}`),
    action: (event: ActionEvent) => log.push(`${id}:${event.action}:${event.phase}`),
  });
  host.register(tool('terrain'));
  host.register(tool('brick'));
  const send = (action: Action, phase: ActionEvent['phase'] = 'press'): void =>
    events.emit('action', { action, phase, source: 'key' });
  return { store, host, log, send };
};

describe('ToolHost', () => {
  it('activates the tool of the state and changes it with the tool keys', () => {
    const { host, log, send } = setup();
    expect(host.active?.id).toBe('terrain');
    send('toolBrick');
    send('toolBrick', 'release');
    send('primary');
    expect(log).toEqual(['+terrain', '-terrain', '+brick', 'brick:primary:press']);
  });

  it('stops the tool while a picker is open or the mouse is free (UI-08, B-04)', () => {
    const { store, host, log, send } = setup();
    send('pickColor');
    expect(host.active).toBeNull();
    send('primary');
    send('cancel');
    expect(store.get().picker).toBeNull();
    expect(host.active?.id).toBe('terrain');
    store.update((state) => ({ ...state, pointerLocked: false }));
    expect(log).toEqual(['+terrain', '-terrain', '+terrain', '-terrain']);
  });

  it('sends Esc to the tool when no picker is open (CAM-08)', () => {
    const { log, send } = setup();
    send('cancel');
    expect(log).toContain('terrain:cancel:press');
  });

  it('has no active tool for a tool that is not registered', () => {
    const { host, send } = setup();
    send('toolPaint');
    expect(host.active).toBeNull();
    expect(host.status().label).toBeNull();
    expect(() => host.register({ id: 'brick' })).toThrow('registered already');
  });
});
