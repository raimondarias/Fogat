/** Every text of the home page, the header and the footer, one file per
 * language in ./texts/. English is the reference every other language is
 * checked against by build.mjs. */
import ar from './texts/ar.mjs';
import cs from './texts/cs.mjs';
import de from './texts/de.mjs';
import el from './texts/el.mjs';
import en from './texts/en.mjs';
import es from './texts/es.mjs';
import fr from './texts/fr.mjs';
import hu from './texts/hu.mjs';
import id from './texts/id.mjs';
import it from './texts/it.mjs';
import ja from './texts/ja.mjs';
import ko from './texts/ko.mjs';
import nl from './texts/nl.mjs';
import pl from './texts/pl.mjs';
import pt from './texts/pt.mjs';
import ro from './texts/ro.mjs';
import ru from './texts/ru.mjs';
import sv from './texts/sv.mjs';
import tr from './texts/tr.mjs';
import uk from './texts/uk.mjs';
import vi from './texts/vi.mjs';
import zh from './texts/zh.mjs';
import zhTW from './texts/zh-TW.mjs';

/** The languages of the app, in the same order as its selector. */
export const LANG_ORDER = [
  'en', 'es', 'pt', 'fr', 'de', 'it', 'nl', 'sv', 'pl', 'cs', 'ro', 'hu', 'el', 'ru', 'uk', 'tr', 'ar', 'id',
  'vi', 'zh', 'zh-TW', 'ja', 'ko',
];

export const TEXTS = {
  en, es, pt, fr, de, it, nl, sv, pl, cs, ro, hu, el, ru, uk, tr, ar, id, vi, zh, 'zh-TW': zhTW, ja, ko,
};
