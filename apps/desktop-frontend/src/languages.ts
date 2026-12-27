const flags = import.meta.glob<string>('./assets/flags/*.svg', { query: '?url', import: 'default', eager: true });

/** Each language by its own name. A new one also needs `locales/<code>.json`,
 * `locales/backend.<code>.json`, its flag, its texts in the phone app and its
 * code in `LANGUAGES` of fogat-core. `check:messages` says what is missing. */
export const LANGUAGES = [
  { value: 'en', label: 'English' },
  { value: 'es', label: 'Español' },
  { value: 'pt', label: 'Português (Brasil)' },
  { value: 'fr', label: 'Français' },
  { value: 'de', label: 'Deutsch' },
  { value: 'it', label: 'Italiano' },
  { value: 'nl', label: 'Nederlands' },
  { value: 'sv', label: 'Svenska' },
  { value: 'pl', label: 'Polski' },
  { value: 'cs', label: 'Čeština' },
  { value: 'ro', label: 'Română' },
  { value: 'hu', label: 'Magyar' },
  { value: 'el', label: 'Ελληνικά' },
  { value: 'ru', label: 'Русский' },
  { value: 'uk', label: 'Українська' },
  { value: 'tr', label: 'Türkçe' },
  { value: 'ar', label: 'العربية' },
  { value: 'id', label: 'Bahasa Indonesia' },
  { value: 'vi', label: 'Tiếng Việt' },
  { value: 'zh', label: '简体中文' },
  { value: 'zh-TW', label: '繁體中文（台灣）' },
  { value: 'ja', label: '日本語' },
  { value: 'ko', label: '한국어' },
].map((language) => ({ ...language, icon: flags[`./assets/flags/${language.value}.svg`] }));
