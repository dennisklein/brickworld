/**
 * STUB. The thread "Camera and UI" replaces this file with the real module.
 * Keep the exported names and their types: src/app/main.ts imports them.
 */
import type { UiDeps } from '@core/game';
import type { UiHost } from '@core/ui';

/** Makes containers and shows the prompt. It has no panel, no pickers and no crosshair. */
export const createUi = ({ uiRoot }: UiDeps): UiHost => {
  const prompt = document.createElement('p');
  prompt.className = 'prompt';
  prompt.hidden = true;
  uiRoot.append(prompt);
  return {
    mount: (id, slot) => {
      const element = document.createElement('div');
      element.id = `ui-${id}`;
      element.dataset.slot = slot;
      uiRoot.append(element);
      return element;
    },
    setPrompt: (text) => {
      prompt.textContent = text ?? '';
      prompt.hidden = text === null;
    },
    update: () => {},
  };
};
