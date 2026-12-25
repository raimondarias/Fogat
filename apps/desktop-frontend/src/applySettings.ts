import type { Settings } from './api';
import { applyAppearance, calm } from './composables/appearance';
import { setLocale } from './i18n';

/** Only for the loading screen, which is there before the settings are read. */
export function rememberedLocale(): string {
  return localStorage.getItem('fogat-language') ?? navigator.language.slice(0, 2);
}

/** Applies saved language and appearance to the current UI. */
export function applySettings(settings: Settings): void {
  setLocale(settings.language);
  applyAppearance(settings);
  document.documentElement.lang = settings.language;
  localStorage.setItem('fogat-language', settings.language);
  localStorage.setItem('fogat-calm', String(calm.value));
}
