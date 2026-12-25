import type { Settings } from './api';
import { applyAppearance } from './composables/appearance';
import { setLocale } from './i18n';

/** Applies saved language and appearance to the current UI. */
export function applySettings(settings: Settings): void {
  setLocale(settings.language);
  applyAppearance(settings);
  document.documentElement.lang = settings.language;
}
