/** Every text of the documentation page, one file per language in
 * ./docs-texts/. English is the reference the others are checked against. */
import ar from './docs-texts/ar.mjs';
import cs from './docs-texts/cs.mjs';
import de from './docs-texts/de.mjs';
import el from './docs-texts/el.mjs';
import en from './docs-texts/en.mjs';
import es from './docs-texts/es.mjs';
import fr from './docs-texts/fr.mjs';
import hu from './docs-texts/hu.mjs';
import id from './docs-texts/id.mjs';
import it from './docs-texts/it.mjs';
import ja from './docs-texts/ja.mjs';
import ko from './docs-texts/ko.mjs';
import nl from './docs-texts/nl.mjs';
import pl from './docs-texts/pl.mjs';
import pt from './docs-texts/pt.mjs';
import ro from './docs-texts/ro.mjs';
import ru from './docs-texts/ru.mjs';
import sv from './docs-texts/sv.mjs';
import tr from './docs-texts/tr.mjs';
import uk from './docs-texts/uk.mjs';
import vi from './docs-texts/vi.mjs';
import zh from './docs-texts/zh.mjs';
import zhTW from './docs-texts/zh-TW.mjs';

export const DOCS = {
  en, es, pt, fr, de, it, nl, sv, pl, cs, ro, hu, el, ru, uk, tr, ar, id, vi, zh, 'zh-TW': zhTW, ja, ko,
};
