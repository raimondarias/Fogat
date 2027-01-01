import { computed, ref, shallowRef } from 'vue';

import { LANGUAGES, type Locale } from './languages';
import en from './locales/en.json';
import { inside } from './here';
import { link, LOST } from './link';
import { read, write } from './store';

export { LANGUAGES, type Locale };
export type TextKey = keyof typeof en;
type Texts = Record<string, string>;

const isLocale = (text: string): text is Locale => LANGUAGES.some((one) => one.value === text);
/** `es-MX` is `es`, and the Chinese of Taiwan and Hong Kong is not that of China. */
function languageOf(tag: string): string {
  if (/^zh\b/i.test(tag)) return /\b(hant|tw|hk|mo)\b/i.test(tag) ? 'zh-TW' : 'zh';
  return tag.slice(0, 2);
}
const own = navigator.languages.map(languageOf).find(isLocale) ?? 'en';
export const locale = ref<Locale>('en');
/** Arabic is written from right to left. */
export const rtl = computed(() => locale.value === 'ar');
/** For dates and numbers: the console and the rest use these digits. */
export const formatLocale = computed(() => (rtl.value ? 'ar-u-nu-latn' : locale.value));

/** Between the things of a list. */
export const comma = computed(() => (rtl.value ? '، ' : /^(zh|ja)/.test(locale.value) ? '、' : ', '));

/** Only English is always there: each of the others arrives when it is chosen. */
const files = import.meta.glob<Texts>(['./locales/*.json', '!./locales/en.json'], { import: 'default' });
const texts = shallowRef<Texts>(en);
/** The PC writes its messages in English: that text is the key of its translation. */
const core = import.meta.glob<Texts>('../../desktop-frontend/src/locales/backend.*.json', { import: 'default' });
let patterns: { pattern: RegExp; text: string }[] = [];

let wanted = '';
/** Fails, and stays as it was, when the texts cannot be read. */
export async function setLocale(value: Locale) {
  wanted = value;
  const [mine, fromPc, ofSettings] = await Promise.all([
    files[`./locales/${value}.json`]?.() ?? en,
    core[`../../desktop-frontend/src/locales/backend.${value}.json`]?.().catch(() => ({})) ?? {},
    // Already in use in the language there was.
    Object.keys(settings.value).length ? textsOfSettings(value) : undefined,
  ]);
  // Another one was chosen meanwhile.
  if (wanted !== value) return;
  texts.value = mine;
  if (ofSettings) settings.value = ofSettings;
  locale.value = value;
  document.documentElement.lang = value;
  document.documentElement.dir = rtl.value ? 'rtl' : 'ltr';
  patterns = Object.entries<string>(fromPc)
    .sort(([a], [b]) => b.replaceAll('{}', '').length - a.replaceAll('{}', '').length)
    .map(([source, text]) => ({
      text,
      pattern: new RegExp(`^${source.split('{}').map((p) => p.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('([\\s\\S]*?)')}$`),
    }));
  // The notices with the app closed read it from here.
  await write('language', value);
}

/** What both apps say about the same settings is written once, with the desktop app.
 * It is large, so it only arrives with the pages that need it. */
const shared = import.meta.glob<Texts>('../../desktop-frontend/src/locales/{[a-z][a-z],zh-TW}.json', { import: 'default' });
const settings = shallowRef<Texts>({});
const textsOfSettings = (value: Locale) => shared[`../../desktop-frontend/src/locales/${value}.json`]?.();
export async function loadSettingTexts() {
  const value = locale.value;
  const loaded = await textsOfSettings(value);
  // Another language was chosen meanwhile.
  if (value !== locale.value) return loadSettingTexts();
  if (loaded) settings.value = loaded;
}
export const sOptional = (key: string): string | undefined => settings.value[key];
/** With the servers of the phone itself on screen, what speaks of the PC is said of the phone. */
const ofHere = (key: string): string | undefined => (inside.value ? (texts.value[`${key}.here`] ?? (en as Texts)[`${key}.here`]) : undefined);
export const s = (key: string, params: Record<string, string | number> = {}): string => fill(ofHere(key) ?? settings.value[key] ?? key, params);

export async function startLanguage() {
  const [kept, before] = await Promise.all([read<string>('language'), read<string>('languageOfPhone')]).catch(() => []);
  // Chosen here, it stays; but the phone itself may speak another one since then.
  const changed = before !== undefined && before !== own;
  await setLocale(kept && isLocale(kept) && !changed ? kept : own);
  await write('languageOfPhone', own).catch(() => undefined);
}

/** Among Arabic, a name, a path or a size in Latin letters keeps its own order. */
export const isolated = (text: string): string => (rtl.value && /[A-Za-z]/.test(text) ? `\u2068${text}\u2069` : text);

function fill(text: string, params: Record<string, string | number>): string {
  for (const [name, value] of Object.entries(params)) text = text.replaceAll(`{${name}}`, isolated(String(value)));
  return text;
}

export function t(key: TextKey, params: Record<string, string | number> = {}): string {
  return fill(ofHere(key) ?? texts.value[key] ?? en[key], params);
}

/** The text of a problem, whoever it comes from. */
export function problem(error: unknown): string {
  const message = error instanceof Error ? error.message : String(error);
  if (message === LOST) return t(link.guest ? 'guest.lost' : 'error.lost');
  for (const { pattern, text } of patterns) {
    const match = pattern.exec(message);
    let i = 0;
    if (match) return text.replace(/\{\}/g, () => isolated(match[++i] ?? ''));
  }
  return message;
}

export const formatDate = (value: string | number): string =>
  new Intl.DateTimeFormat(formatLocale.value, { dateStyle: 'medium', timeStyle: 'short' }).format(new Date(value));

export function formatSize(bytes: number): string {
  const [value, unit] = bytes >= 1024 ** 3 ? [bytes / 1024 ** 3, 'GB'] : [bytes / 1024 ** 2, 'MB'];
  return isolated(`${new Intl.NumberFormat(formatLocale.value, { maximumFractionDigits: 1 }).format(value)} ${unit}`);
}

/** Most settings weigh far less than a megabyte. */
export const formatSmallSize = (bytes: number): string => (bytes < 1024 ** 2 ? isolated(`${Math.ceil(bytes / 1024)} KB`) : formatSize(bytes));

/** These write the units of time the same way. */
const SAME_UNITS = ['en', 'es', 'pt', 'fr', 'de', 'it'];
function inUnit(value: number, unit: 'day' | 'hour' | 'minute'): string {
  if (SAME_UNITS.includes(locale.value)) return `${value} ${{ day: 'd', hour: 'h', minute: 'min' }[unit]}`;
  return new Intl.NumberFormat(formatLocale.value, { style: 'unit', unit, unitDisplay: 'short' }).format(value);
}

export function formatTime(seconds: number): string {
  const minutes = Math.floor(seconds / 60);
  const [days, hours] = [Math.floor(minutes / 1440), Math.floor((minutes % 1440) / 60)];
  if (days) return `${inUnit(days, 'day')} ${inUnit(hours, 'hour')}`;
  if (hours) return `${inUnit(hours, 'hour')} ${inUnit(minutes % 60, 'minute')}`;
  return minutes > 0 ? inUnit(minutes, 'minute') : `< ${inUnit(1, 'minute')}`;
}
