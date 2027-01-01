import { getCurrentWindow } from '@tauri-apps/api/window';
import { ref, watch } from 'vue';

const KEY = 'fogat-sidebar';
/** Whether the sidebar shows only its icons. It is remembered on this computer. */
export const collapsed = ref(localStorage.getItem(KEY) === 'collapsed');
watch(collapsed, (on) => localStorage.setItem(KEY, on ? 'collapsed' : 'open'));

export const system = /Mac/.test(navigator.userAgent) ? 'macOS' : /Win/.test(navigator.userAgent) ? 'Windows' : 'Linux';

/** On macOS the window buttons are over the top bar, except in full screen. */
export const windowButtons = ref(system === 'macOS');
export async function watchWindowButtons(): Promise<void> {
  if (system !== 'macOS') return;
  const check = async () => {
    windowButtons.value = !(await getCurrentWindow().isFullscreen().catch(() => false));
  };
  window.addEventListener('resize', () => void check());
  await check();
}
