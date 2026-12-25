import flagDe from './assets/flags/de.svg?url';
import flagEn from './assets/flags/en.svg?url';
import flagEs from './assets/flags/es.svg?url';
import flagFr from './assets/flags/fr.svg?url';
import flagIt from './assets/flags/it.svg?url';
import flagPt from './assets/flags/pt.svg?url';

/** Each language by its own name. A new one also needs `locales/<code>.json`,
 * `locales/backend.<code>.json` and its code in `LANGUAGES` of fogat-core. */
export const LANGUAGES = [
  { value: 'en', label: 'English', icon: flagEn },
  { value: 'es', label: 'Español', icon: flagEs },
  { value: 'pt', label: 'Português (Brasil)', icon: flagPt },
  { value: 'fr', label: 'Français', icon: flagFr },
  { value: 'de', label: 'Deutsch', icon: flagDe },
  { value: 'it', label: 'Italiano', icon: flagIt },
];
