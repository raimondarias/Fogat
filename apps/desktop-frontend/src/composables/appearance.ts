import { ref } from 'vue';

import { ACCENTS, DEFAULT_ACCENT, paletteOf } from '../accents';
import { setAppIcon, type Settings } from '../api';

export type Look = Pick<Settings, 'theme' | 'accent' | 'density' | 'interfaceSize' | 'reduceMotion'>;

export const ORIGINAL_LOOK: Look = {
  theme: 'dark',
  accent: DEFAULT_ACCENT,
  density: 'comfortable',
  interfaceSize: 'normal',
  reduceMotion: false,
};

const systemCalm = window.matchMedia('(prefers-reduced-motion: reduce)');
const systemLight = window.matchMedia('(prefers-color-scheme: light)');
/** Whether nothing should move, because the system or the person asked for it. */
export const calm = ref(systemCalm.matches);

let current: Look = ORIGINAL_LOOK;
let iconColor: string = ACCENTS[DEFAULT_ACCENT].brand;
let iconTimer: ReturnType<typeof setTimeout> | undefined;

export function applyAppearance(look: Look): void {
  current = look;
  const root = document.documentElement;
  const light = look.theme === 'light' || (look.theme === 'system' && systemLight.matches);
  root.dataset.theme = light ? 'light' : 'dark';
  root.toggleAttribute('data-black', look.theme === 'black');
  root.dataset.density = look.density;
  root.dataset.size = look.interfaceSize;
  calm.value = look.reduceMotion || systemCalm.matches;
  root.dataset.motion = calm.value ? 'reduce' : 'full';

  const { brand, spark, text } = paletteOf(look.accent, light);
  root.style.setProperty('--color-brand', brand);
  root.style.setProperty('--color-spark', spark);
  root.style.setProperty('--color-accent-contrast', text);

  // A color picker sends many colors in a row: only the last one matters.
  clearTimeout(iconTimer);
  if (brand !== iconColor) {
    iconTimer = setTimeout(() => {
      iconColor = brand;
      // Without it Fogat works just the same.
      setAppIcon(brand).catch(() => undefined);
    }, 250);
  }
}

const again = () => applyAppearance(current);
systemCalm.addEventListener('change', again);
systemLight.addEventListener('change', again);
