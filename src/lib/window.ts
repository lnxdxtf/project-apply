import { ref } from 'vue';
import { getCurrentWindow } from '@tauri-apps/api/window';

import { IS_TAURI } from './api';

/**
 * Controles da janela sem decoração nativa (Windows).
 * O arrasto usa `data-tauri-drag-region`; o duplo-clique alterna maximizar/restaurar.
 */
export const windowState = {
  available: IS_TAURI,
  maximized: ref(false),
};

const appWindow = IS_TAURI ? getCurrentWindow() : null;
let initialized = false;

async function syncMaximized() {
  if (!appWindow) return;
  try {
    windowState.maximized.value = await appWindow.isMaximized();
  } catch {
    /* janela ainda não pronta */
  }
}

export function initWindowControls() {
  if (!appWindow || initialized) return;
  initialized = true;
  void syncMaximized();
  void appWindow.onResized(() => {
    void syncMaximized();
  });
}

export function minimizeWindow() {
  void appWindow?.minimize();
}

export async function toggleMaximizeWindow() {
  if (!appWindow) return;
  await appWindow.toggleMaximize();
  await syncMaximized();
}

export function closeWindow() {
  void appWindow?.close();
}
