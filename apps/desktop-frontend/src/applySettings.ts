import type { Settings } from './api';
import { setLocale } from './i18n';

/** Applies saved language and theme to the current UI. */
export function applySettings(settings: Settings): void {
  setLocale(settings.language);
  document.documentElement.dataset.theme = settings.theme === 'light' ? 'light' : 'dark';
  document.documentElement.lang = settings.language;
}
