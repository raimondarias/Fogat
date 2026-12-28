import { computed, ref, shallowRef } from 'vue';

import en from './locales/en.json';
import { maskSensitive, streamerMode } from './composables/privacy';

export type TextKey = keyof typeof en;
/** Every text that has a `.one` and a `.other`. */
type PluralKey = TextKey extends infer K ? (K extends `${infer Base}.one` ? Base : never) : never;
type Texts = Record<string, string>;

/** Only English is always there: each of the others arrives when it is chosen. */
const files = import.meta.glob<Texts>('./locales/*.json', { import: 'default' });
const texts = shallowRef<Texts>(en);
/** What the Rust side says, in the current language. */
const backend = shallowRef<Texts>({});

/** Current UI language. Starts in international English; saved Settings can switch it. */
export const locale = ref('en');
/** Arabic is written from right to left. */
export const rtl = computed(() => locale.value === 'ar');
/** For dates and numbers. Everything around them, like the console, uses these digits. */
export const formatLocale = computed(() => (rtl.value ? 'ar-u-nu-latn' : locale.value));

/** Between the things of a list. */
export const comma = computed(() => (rtl.value ? '، ' : /^(zh|ja)/.test(locale.value) ? '、' : ', '));

let wanted = '';
/** Nothing changes until its texts are there; if they cannot be read, it stays as it was. */
export async function setLocale(value: string): Promise<void> {
  wanted = value;
  if (value === locale.value) return;
  const [own, core] = [files[`./locales/${value}.json`], files[`./locales/backend.${value}.json`]];
  if (value !== 'en' && (!own || !core)) return;
  const loaded = await Promise.all([own?.() ?? en, core?.() ?? {}]).catch(() => null);
  // Another one was chosen meanwhile.
  if (!loaded || wanted !== value) return;
  [texts.value, backend.value] = loaded;
  locale.value = value;
  document.documentElement.lang = value;
  document.documentElement.dir = rtl.value ? 'rtl' : 'ltr';
}

/** Among Arabic, a name, a path or a size in Latin letters keeps its own order. */
export const isolated = (text: string): string => (rtl.value && /[A-Za-z]/.test(text) ? `\u2068${text}\u2069` : text);
/** Without those marks, for what is saved or leaves the app. */
export const bare = (text: string): string => text.replace(/[\u2068\u2069]/g, '');

function fill(text: string, params: Record<string, string | number>): string {
  for (const [name, value] of Object.entries(params)) {
    const shown = streamerMode.value ? maskSensitive(String(value)) : String(value);
    text = text.replaceAll(`{${name}}`, isolated(shown));
  }
  return text;
}

export function t(key: TextKey, params: Record<string, string | number> = {}): string {
  return fill(texts.value[key] ?? en[key], params);
}

/** For texts that may not exist, like the settings of another program. */
export function tOptional(key: string): string | undefined {
  return texts.value[key];
}

const plurals = computed(() => new Intl.PluralRules(locale.value));
/** The text for that amount: `<key>.one`, `<key>.other` and those the language adds. */
export function tn(key: PluralKey, count: number): string {
  const form = count === 1 ? 'one' : plurals.value.select(count);
  const text = texts.value[`${key}.${form}`];
  // In Russian 21 also goes with "one", unless that text does not say the number.
  const fits = text && (form !== 'one' || count === 1 || text.includes('{count}'));
  return fill(fits ? text : (texts.value[`${key}.other`] ?? en[`${key}.other`]), { count });
}

// The Rust side writes its messages in English. As in gettext, that text is the
// key of its translation, with `{}` in place of each variable part.
const backendPatterns = computed(() =>
  Object.keys(backend.value)
  .map((source) => ({
    source,
    pattern: new RegExp(
      `^${source
        .split('{}')
        .map((part) => part.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'))
        .join('([\\s\\S]*?)')}$`,
    ),
    fixedLength: source.replaceAll('{}', '').length,
  }))
  // The most specific first: a short template could match a longer message.
  .sort((a, b) => b.fixedLength - a.fixedLength),
);

export function tBackend(message: string): string {
  if (locale.value === 'en') return message;
  for (const { source, pattern } of backendPatterns.value) {
    const match = pattern.exec(message);
    if (!match) continue;
    let index = 0;
    return backend.value[source]!.replace(/\{\}/g, () => isolated(tBackend(match[++index] ?? '')));
  }
  return message;
}

export function formatDate(iso: string, withTime = false): string {
  const date = new Date(iso);
  if (!iso || Number.isNaN(date.getTime())) return iso;
  return new Intl.DateTimeFormat(formatLocale.value, {
    dateStyle: 'medium',
    ...(withTime ? { timeStyle: 'short' } : {}),
  }).format(date);
}

/** Hour of a moment in seconds since 1970. */
export function formatTime(seconds: number): string {
  return new Intl.DateTimeFormat(formatLocale.value, { timeStyle: 'short' }).format(seconds * 1000);
}

/** These write the units of time the same way. */
const SAME_UNITS = ['en', 'es', 'pt', 'fr', 'de', 'it'];
function inUnit(value: number, unit: 'day' | 'hour' | 'minute'): string {
  if (SAME_UNITS.includes(locale.value)) return `${value} ${{ day: 'd', hour: 'h', minute: 'min' }[unit]}`;
  return new Intl.NumberFormat(formatLocale.value, { style: 'unit', unit, unitDisplay: 'short' }).format(value);
}

/** Time a server has been on. */
export function formatUptime(seconds: number): string {
  const minutes = Math.floor(seconds / 60);
  const [days, hours] = [Math.floor(minutes / 1440), Math.floor((minutes % 1440) / 60)];
  if (days) return `${inUnit(days, 'day')} ${inUnit(hours, 'hour')}`;
  if (hours) return `${inUnit(hours, 'hour')} ${inUnit(minutes % 60, 'minute')}`;
  return minutes ? inUnit(minutes, 'minute') : `< ${inUnit(1, 'minute')}`;
}

export function formatNumber(value: number): string {
  return new Intl.NumberFormat(formatLocale.value, { notation: 'compact' }).format(value);
}

export function formatSize(bytes: number): string {
  if (bytes < 1024 ** 2) return isolated(`${Math.ceil(bytes / 1024)} KB`);
  const [value, unit] = bytes >= 1024 ** 3 ? [bytes / 1024 ** 3, 'GB'] : [bytes / 1024 ** 2, 'MB'];
  return isolated(`${new Intl.NumberFormat(formatLocale.value, { maximumFractionDigits: 1 }).format(value)} ${unit}`);
}

export function formatPlayed(minutes: number): string {
  const hours = Math.floor(minutes / 60);
  return hours ? inUnit(hours, 'hour') : inUnit(minutes, 'minute');
}

export function formatRam(mb: number): string {
  const gb = Math.round((mb / 1024) * 100) / 100;
  // 5000 MB is not 4.88 GB: only exact sizes are shown in GB.
  if (Math.round(gb * 1024) !== mb) return isolated(`${mb} MB`);
  return isolated(`${gb.toLocaleString(formatLocale.value)} GB`);
}
