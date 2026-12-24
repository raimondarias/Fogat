import { ref } from 'vue';

import en from './locales/en.json';
import es from './locales/es.json';

export type Locale = 'es' | 'en';

const dictionaries: Record<Locale, Record<string, string>> = { es, en };

/** Current UI language. Starts in international English; saved Settings can switch it to Spanish. */
export const locale = ref<Locale>('en');

export function setLocale(value: string): void {
  if (value === 'en' || value === 'es') locale.value = value;
}

export function t(key: string, params?: Record<string, string | number>): string {
  let text = dictionaries[locale.value][key] ?? dictionaries.en[key] ?? dictionaries.es[key] ?? key;
  if (params) {
    for (const [name, value] of Object.entries(params)) {
      text = text.replaceAll(`{${name}}`, String(value));
    }
  }
  return text;
}
