import type { Settings } from './api';
import { applyAppearance } from './composables/appearance';
import { autoBackups } from './composables/tasks';
import { setLocale } from './i18n';

/** Applies saved language and appearance to the current UI. */
export function applySettings(settings: Settings): void {
  setLocale(settings.language);
  autoBackups.value = settings.backupsIntervalHours !== 0;
  applyAppearance(settings);
  document.documentElement.lang = settings.language;
}
