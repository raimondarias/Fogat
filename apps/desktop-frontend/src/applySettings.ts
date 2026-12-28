import type { Settings } from './api';
import { applyAppearance, calm } from './composables/appearance';
import { applyStreamer } from './composables/privacy';
import { setLocale } from './i18n';

/** `es-MX` is `es`, and the Chinese of Taiwan and Hong Kong is not that of China. */
function languageOf(tag: string): string {
  if (/^zh\b/i.test(tag)) return /\b(hant|tw|hk|mo)\b/i.test(tag) ? 'zh-TW' : 'zh';
  return tag.slice(0, 2);
}

/** Only for the loading screen, which is there before the settings are read. */
export function rememberedLocale(): string {
  return localStorage.getItem('fogat-language') ?? languageOf(navigator.language);
}

/** Applies saved language and appearance to the current UI. */
export function applySettings(settings: Settings): Promise<void> {
  applyAppearance(settings);
  applyStreamer(settings.streamerMode);
  localStorage.setItem('fogat-language', settings.language);
  localStorage.setItem('fogat-calm', String(calm.value));
  return setLocale(settings.language);
}
