import { getCurrentWindow } from '@tauri-apps/api/window';
import { computed, ref, watch } from 'vue';

const KEY = 'fogat-sidebar';
/** Fogat on the phone itself, with the servers in it. */
export const phone = /Android/.test(navigator.userAgent);

/** Whether the sidebar shows only its icons. It is remembered on this computer. */
const folded = ref(localStorage.getItem(KEY) === 'collapsed');
/** On a screen this narrow, the sidebar goes over the page and only when asked. */
const narrowScreen = window.matchMedia('(max-width: 767px)');
export const narrow = ref(narrowScreen.matches);
export const drawer = ref(false);
narrowScreen.addEventListener('change', ({ matches }) => {
  narrow.value = matches;
  drawer.value = false;
});
export const collapsed = computed({
  get: () => !narrow.value && folded.value,
  set: (on) => (folded.value = on),
});
watch(folded, (on) => localStorage.setItem(KEY, on ? 'collapsed' : 'open'));

export const system = phone ? 'Android' : /Mac/.test(navigator.userAgent) ? 'macOS' : /Win/.test(navigator.userAgent) ? 'Windows' : 'Linux';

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
