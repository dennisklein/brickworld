/**
 * The contract for tools, and the host that gives them input.
 *
 * A tool is the code behind one `ToolId`: src/terrain brings the Terrain tool and
 * src/bricktools brings Brick, Paint and Delete. A tool registers at the `ToolHost`.
 * The host handles the keys that are the same everywhere (tools and pickers) and
 * sends all other actions to the active tool.
 */
import type { ActionEvent, Input } from './input';
import {
  type GameState,
  type Store,
  type ToolId,
  acceptsGameInput,
  activeTool,
  closePicker,
  pressTool,
  togglePicker,
} from './state';

/** C-06: each tool has its own crosshair shape. Paint shows a drop in the selected color. */
export type CrosshairShape = 'plus' | 'square' | 'drop' | 'cross';
export const TOOL_CROSSHAIRS: Readonly<Record<ToolId, CrosshairShape>> = {
  terrain: 'plus',
  brick: 'square',
  paint: 'drop',
  delete: 'cross',
};

/** What the crosshair shows for the active tool. */
export interface ToolStatus {
  /** Text below the crosshair: "Blocked", "No connection" (C-06) or a box size (G-11). */
  readonly label: string | null;
  /** G-11: 'limit' shows the label in yellow. */
  readonly tone: 'normal' | 'limit';
  /** G-13: the target is too far away, so the crosshair is pale. */
  readonly outOfReach: boolean;
}
export const TOOL_STATUS_IDLE: ToolStatus = { label: null, tone: 'normal', outOfReach: false };

export interface Tool {
  readonly id: ToolId;
  /** The tool starts to get input. */
  activate?(): void;
  /**
   * The tool stops to get input: a different tool started, a picker opened, the browser
   * freed the mouse or the place changed. A drag in progress must be cancelled here
   * (TER-06, C-10, B-04).
   */
  deactivate?(): void;
  /** An action while the tool is active. The tool keys and picker keys do not come here. */
  action?(event: ActionEvent): void;
  /** Each frame while the tool is active. `dt` is in seconds. */
  update?(dt: number): void;
  status?(): ToolStatus;
}

const TOOL_ACTIONS = {
  toolTerrain: 'terrain',
  toolBrick: 'brick',
  toolPaint: 'paint',
  toolDelete: 'delete',
} as const;
const PICKER_ACTIONS = { pickBrick: 'brick', pickColor: 'color' } as const;

export class ToolHost {
  private readonly tools = new Map<ToolId, Tool>();
  private current: Tool | null = null;

  constructor(
    private readonly store: Store<GameState>,
    input: Input,
  ) {
    store.subscribe(() => this.sync());
    input.events.on('action', (event) => this.handle(event));
  }

  register(tool: Tool): void {
    if (this.tools.has(tool.id)) throw new Error(`The tool ${tool.id} is registered already`);
    this.tools.set(tool.id, tool);
    this.sync();
  }

  /** The tool that gets input now, or null. */
  get active(): Tool | null {
    return this.current;
  }

  update(dt: number): void {
    this.current?.update?.(dt);
  }

  status(): ToolStatus {
    return this.current?.status?.() ?? TOOL_STATUS_IDLE;
  }

  private sync(): void {
    const state = this.store.get();
    const id = acceptsGameInput(state) ? activeTool(state) : null;
    const next = (id && this.tools.get(id)) ?? null;
    if (next === this.current) return;
    this.current?.deactivate?.();
    this.current = next;
    next?.activate?.();
  }

  private handle(event: ActionEvent): void {
    const { action } = event;
    if (event.phase === 'press') {
      if (action in TOOL_ACTIONS) {
        const tool = TOOL_ACTIONS[action as keyof typeof TOOL_ACTIONS];
        return this.store.update((state) => pressTool(state, tool));
      }
      if (action in PICKER_ACTIONS) {
        const picker = PICKER_ACTIONS[action as keyof typeof PICKER_ACTIONS];
        return this.store.update((state) => togglePicker(state, picker));
      }
      // CAM-08: Esc closes a picker first.
      if (action === 'cancel' && this.store.get().picker !== null) {
        return this.store.update(closePicker);
      }
    } else if (action in TOOL_ACTIONS || action in PICKER_ACTIONS) {
      return;
    }
    this.current?.action?.(event);
  }
}
