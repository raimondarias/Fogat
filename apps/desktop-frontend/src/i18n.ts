import { ref } from 'vue';

import backendEs from './locales/backend.es.json';
import en from './locales/en.json';
import es from './locales/es.json';

export type Locale = 'es' | 'en';
export type TextKey = keyof typeof en;
/** Every text that has a `.one` and a `.other`. */
type PluralKey = TextKey extends infer K ? (K extends `${infer Base}.one` ? Base : never) : never;

const dictionaries: Record<Locale, Record<TextKey, string>> = { es, en };

/** Current UI language. Starts in international English; saved Settings can switch it to Spanish. */
export const locale = ref<Locale>('en');

export function setLocale(value: string): void {
  if (value === 'en' || value === 'es') locale.value = value;
}

export function t(key: TextKey, params?: Record<string, string | number>): string {
  let text = dictionaries[locale.value][key];
  for (const [name, value] of Object.entries(params ?? {})) {
    text = text.replaceAll(`{${name}}`, String(value));
  }
  return text;
}

/** For texts that may not exist, like the settings of another program. */
export function tOptional(key: string): string | undefined {
  return (dictionaries[locale.value] as Record<string, string>)[key];
}

/** Singular or plural text: `<key>.one` or `<key>.other`. */
export function tn(key: PluralKey, count: number): string {
  return t(count === 1 ? `${key}.one` : `${key}.other`, { count });
}

// The Rust side writes its messages in English. As in gettext, that text is the
// key of its translation, with `{}` in place of each variable part.
const backendPatterns = Object.entries(backendEs)
  .map(([source, translation]) => ({
    pattern: new RegExp(
      `^${source
        .split('{}')
        .map((part) => part.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'))
        .join('([\\s\\S]*?)')}$`,
    ),
    translation,
    fixedLength: source.replaceAll('{}', '').length,
  }))
  // The most specific first: a short template could match a longer message.
  .sort((a, b) => b.fixedLength - a.fixedLength);

export function tBackend(message: string): string {
  if (locale.value === 'en') return message;
  for (const { pattern, translation } of backendPatterns) {
    const match = pattern.exec(message);
    if (!match) continue;
    let index = 0;
    return translation.replace(/\{\}/g, () => tBackend(match[++index] ?? ''));
  }
  return message;
}

export function formatDate(iso: string, withTime = false): string {
  const date = new Date(iso);
  if (!iso || Number.isNaN(date.getTime())) return iso;
  return new Intl.DateTimeFormat(locale.value, {
    dateStyle: 'medium',
    ...(withTime ? { timeStyle: 'short' } : {}),
  }).format(date);
}

/** Hour of a moment in seconds since 1970. */
export function formatTime(seconds: number): string {
  return new Intl.DateTimeFormat(locale.value, { timeStyle: 'short' }).format(seconds * 1000);
}

/** Time a server has been on. */
export function formatUptime(seconds: number): string {
  const minutes = Math.floor(seconds / 60);
  const [days, hours] = [Math.floor(minutes / 1440), Math.floor((minutes % 1440) / 60)];
  if (days) return `${days} d ${hours} h`;
  if (hours) return `${hours} h ${minutes % 60} min`;
  return minutes ? `${minutes} min` : '< 1 min';
}

export function formatNumber(value: number): string {
  return new Intl.NumberFormat(locale.value, { notation: 'compact' }).format(value);
}

export function formatSize(bytes: number): string {
  if (bytes < 1024 ** 2) return `${Math.ceil(bytes / 1024)} KB`;
  const [value, unit] = bytes >= 1024 ** 3 ? [bytes / 1024 ** 3, 'GB'] : [bytes / 1024 ** 2, 'MB'];
  return `${new Intl.NumberFormat(locale.value, { maximumFractionDigits: 1 }).format(value)} ${unit}`;
}

export function formatPlayed(minutes: number): string {
  const hours = Math.floor(minutes / 60);
  return hours ? `${hours} h` : `${minutes} min`;
}

export function formatRam(mb: number): string {
  return mb % 1024 === 0 ? `${mb / 1024} GB` : `${mb} MB`;
}
