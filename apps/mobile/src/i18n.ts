import { ref, shallowRef } from 'vue';

import de from './locales/de.json';
import en from './locales/en.json';
import es from './locales/es.json';
import fr from './locales/fr.json';
import it from './locales/it.json';
import pt from './locales/pt.json';
import { LOST } from './link';
import { read, write } from './store';

export type TextKey = keyof typeof en;
const dictionaries = { en, es, pt, fr, de, it } satisfies Record<string, Record<TextKey, string>>;
export type Locale = keyof typeof dictionaries;
export const LANGUAGES: { value: Locale; label: string }[] = [
  { value: 'es', label: 'Español' },
  { value: 'en', label: 'English' },
  { value: 'pt', label: 'Português' },
  { value: 'fr', label: 'Français' },
  { value: 'de', label: 'Deutsch' },
  { value: 'it', label: 'Italiano' },
];

const isLocale = (text: string): text is Locale => text in dictionaries;
const own = navigator.languages.map((l) => l.slice(0, 2)).find(isLocale) ?? 'en';
export const locale = ref<Locale>(own);

/** The PC writes its messages in English: that text is the key of its translation. */
const files = import.meta.glob<Record<string, string>>('../../desktop-frontend/src/locales/backend.*.json', { import: 'default' });
let patterns: { pattern: RegExp; text: string }[] = [];

export async function setLocale(value: Locale) {
  locale.value = value;
  document.documentElement.lang = value;
  // The notices with the app closed read it from here.
  await write('language', value);
  const load = files[`../../desktop-frontend/src/locales/backend.${value}.json`];
  const texts: Record<string, string> = load ? await load().catch(() => ({})) : {};
  patterns = Object.entries(texts)
    .sort(([a], [b]) => b.replaceAll('{}', '').length - a.replaceAll('{}', '').length)
    .map(([source, text]) => ({
      text,
      pattern: new RegExp(`^${source.split('{}').map((p) => p.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('([\\s\\S]*?)')}$`),
    }));
}

/** What both apps say about the same settings is written once, with the desktop app.
 * It is large, so it only arrives with the pages that need it. */
const shared = import.meta.glob<Record<string, string>>('../../desktop-frontend/src/locales/[a-z][a-z].json', { import: 'default' });
const settings = shallowRef<Record<string, string>>({});
export async function loadSettingTexts() {
  const load = shared[`../../desktop-frontend/src/locales/${locale.value}.json`];
  if (load) settings.value = await load();
}
export const sOptional = (key: string): string | undefined => settings.value[key];
export const s = (key: string, params: Record<string, string | number> = {}): string => fill(settings.value[key] ?? key, params);

export async function startLanguage() {
  const kept = await read<string>('language').catch(() => undefined);
  await setLocale(kept && isLocale(kept) ? kept : own);
}

function fill(text: string, params: Record<string, string | number>): string {
  for (const [name, value] of Object.entries(params)) text = text.replaceAll(`{${name}}`, String(value));
  return text;
}

export function t(key: TextKey, params: Record<string, string | number> = {}): string {
  return fill(dictionaries[locale.value][key], params);
}

/** The text of a problem, whoever it comes from. */
export function problem(error: unknown): string {
  const message = error instanceof Error ? error.message : String(error);
  if (message === LOST) return t('error.lost');
  for (const { pattern, text } of patterns) {
    const match = pattern.exec(message);
    let i = 0;
    if (match) return text.replace(/\{\}/g, () => match[++i] ?? '');
  }
  return message;
}

export const formatDate = (value: string | number): string =>
  new Intl.DateTimeFormat(locale.value, { dateStyle: 'medium', timeStyle: 'short' }).format(new Date(value));

export function formatSize(bytes: number): string {
  const [value, unit] = bytes >= 1024 ** 3 ? [bytes / 1024 ** 3, 'GB'] : [bytes / 1024 ** 2, 'MB'];
  return `${new Intl.NumberFormat(locale.value, { maximumFractionDigits: 1 }).format(value)} ${unit}`;
}

export function formatTime(seconds: number): string {
  const minutes = Math.floor(seconds / 60);
  const [days, hours] = [Math.floor(minutes / 1440), Math.floor((minutes % 1440) / 60)];
  if (days) return `${days} d ${hours} h`;
  if (hours) return `${hours} h ${minutes % 60} min`;
  return minutes > 0 ? `${minutes} min` : '< 1 min';
}
