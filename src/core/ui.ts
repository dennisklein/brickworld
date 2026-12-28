/**
 * The UI contract. src/ui implements it.
 *
 * src/ui owns the HTML layer above the game: the main panel (UI-01), the pickers,
 * the crosshair and the shared style. Other modules get a container for their own
 * panels, for example the studio panel (OBJ-04), the Object Control box (REM-02) and
 * the start screen (B-09). Their HTML uses the CSS classes that src/ui/README.md lists.
 */

/** Where a panel of a different module goes. */
export type UiSlot = 'left' | 'right' | 'center' | 'full';

export interface UiHost {
  /** Makes a container in the UI layer. `id` must be unique, for example "studio". */
  mount(id: string, slot: UiSlot): HTMLElement;
  /** G-15, B-04: shows a text such as "Click to continue" at the screen center. Null hides it. */
  setPrompt(text: string | null): void;
  /** Each frame. Updates live data (UI-02). */
  update(dt: number): void;
}
