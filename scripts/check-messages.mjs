// Checks that every message the Rust side can show has its translation in
// each locales/backend.<language>.json, and that all languages match.
// `--list` prints the messages found.
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('..', import.meta.url));
const locales = join(root, 'apps/desktop-frontend/src/locales');
const json = (name) => JSON.parse(readFileSync(join(locales, name), 'utf8'));

// Looks like a sentence but is not shown: SQL, HTTP, paths, what Minecraft prints.
const notShown =
  /^#|^Application Support$|^<!doctype |^HTTP\/1\.1 |^(GET|POST) \/|^(SELECT|UPDATE|INSERT|CREATE|DELETE|PRAGMA|ALTER) |^C:\\|^(Done \(|Saved the (game|world)|You have( not)?|No reason given|System chat: |Player (dis)?connected: |Data saved\.$|Server started\.$|Bedrock level$|This crash report has|Encountered an unexpected|Failed to start the minecraft|(Salir de|Encerrar|Quitter|Esci da) \{\}$|\{\} beenden$|\{\} \{\} \{\} 1 20 true$|item replace entity |replaceitem entity |Could not reserve enough|Invalid maximum heap|Suspected Mod$|Fix: add |Asleep\. |The server is waking|You are not allowed on|The server did not say|The server could not be put|Profiler is now running$)/;

const found = new Set();
for (const dir of ['crates/fogat-core/src', 'crates/fogat-tunnel/src', 'crates/fogat-remote/src', 'apps/desktop/src-tauri/src']) {
  for (const file of readdirSync(join(root, dir)).filter((name) => name.endsWith('.rs') && !name.endsWith('_tests.rs'))) {
    const code = readFileSync(join(root, dir, file), 'utf8')
      .replaceAll('\r\n', '\n')
      .split('#[cfg(test)]\nmod tests')[0]
      .replace(/^\s*\/\/.*$/gm, '')
      // Patterns, for reading what others print.
      .replace(/\br"[^"]*"/g, '')
      // A quotation mark as a character would open a text that never closes.
      .replaceAll(`'"'`, "' '")
      // Only for the log or the person starting it from a terminal.
      .replace(/(logs::\w+|eprintln!|concat!)\((?:[^()]|\([^()]*\))*\)/g, '');
    for (const [, raw] of code.matchAll(/"((?:[^"\\]|\\[\s\S])*)"/g)) {
      const text = raw
        .replace(/\\\n\s*/g, '')
        .replace(/\\"/g, '"')
        .replace(/\{[^{}]*\}/g, '{}');
      // A sentence: starts with a capital or a variable, and has several words.
      const words = text.replaceAll('{}', '').trim().split(/\s+/);
      const sentence = /^(["A-Z{]|playit\.gg )/.test(text) && words.length >= 2 && /[a-z]{2}/.test(text);
      const message = sentence || (text.includes('{}') && words.length >= 4);
      if (message && !notShown.test(text)) found.add(text);
    }
  }
}
if (process.argv.includes('--list')) {
  console.log([...found].join('\n'));
  process.exit(0);
}

const problems = [];
const mobile = join(root, 'apps/mobile/src/locales');
const languagesIn = (dir) =>
  readdirSync(dir)
    .filter((name) => /^[\w-]+\.json$/.test(name))
    .map((name) => name.replace('.json', ''))
    .sort();
const languages = languagesIn(locales).filter((language) => language !== 'en');

// Beyond `.one` and `.other`, which every language has.
const FORMS = {
  ar: ['zero', 'two', 'few', 'many'],
  cs: ['few'],
  pl: ['few', 'many'],
  ro: ['few'],
  ru: ['few', 'many'],
  uk: ['few', 'many'],
};

const holes = (text) => text.split('{}').length;
const names = (text) => (text.match(/\{\w+\}/g) ?? []).sort().join();
/** The direction of each text is decided by the page. */
const marks = /[\u061c\u200e\u200f\u202a-\u202e\u2066-\u2069]/;

function compare(language, where, en, texts) {
  const say = (what, key) => problems.push(`${language}${where}, ${what}: ${key}`);
  const plurals = Object.keys(en).flatMap((key) => (key.endsWith('.one') ? [key.slice(0, -4)] : []));
  const extra = new Map(plurals.flatMap((base) => (FORMS[language] ?? []).map((form) => [`${base}.${form}`, `${base}.other`])));
  for (const key of new Set([...Object.keys(en), ...extra.keys(), ...Object.keys(texts)])) {
    const source = en[key] ?? en[extra.get(key)];
    if (source === undefined) say('no longer used', key);
    else if (!texts[key]) say('missing', key);
    else {
      // "Two servers" may say it without the number.
      const wordy = /\.(zero|two)$/.test(key) && extra.has(key) && !texts[key].includes('{count}');
      if (names(source) !== names(wordy ? `${texts[key]}{count}` : texts[key])) say('different variables', key);
      if (marks.test(texts[key])) say('has marks of direction', key);
    }
  }
}

const en = json('en.json');
const invitations = join(root, 'apps/join/locales');
const enJoin = JSON.parse(readFileSync(join(invitations, 'en.json'), 'utf8'));
const enMobile = JSON.parse(readFileSync(join(mobile, 'en.json'), 'utf8'));
for (const language of languages) {
  let backend, texts, phone, invitation;
  try {
    backend = json(`backend.${language}.json`);
    texts = json(`${language}.json`);
    phone = JSON.parse(readFileSync(join(mobile, `${language}.json`), 'utf8'));
    invitation = JSON.parse(readFileSync(join(invitations, `${language}.json`), 'utf8'));
  } catch (error) {
    problems.push(`${language}, cannot be read: ${error.message}`);
    continue;
  }
  for (const text of found) if (!(text in backend)) problems.push(`${language}, not translated: ${text}`);
  for (const [text, translated] of Object.entries(backend)) {
    if (!found.has(text)) problems.push(`${language}, no longer used: ${text}`);
    if (!translated) problems.push(`${language}, empty: ${text}`);
    if (holes(text) !== holes(translated)) problems.push(`${language}, different variables: ${text}`);
    if (marks.test(translated)) problems.push(`${language}, has marks of direction: ${text}`);
  }
  compare(language, '', en, texts);
  compare(language, ' on the phone', enMobile, phone);
  compare(language, ' in the invitation', enJoin, invitation);
}

// The three places that list the languages have to agree with the files.
const lists = {
  'fogat-core': [readFileSync(join(root, 'crates/fogat-core/src/lib.rs'), 'utf8').match(/LANGUAGES: &\[&str\] = &\[([^\]]*)\]/)?.[1] ?? '', /"([\w-]+)"/g],
  'languages.ts': [readFileSync(join(root, 'apps/desktop-frontend/src/languages.ts'), 'utf8'), /value: '([\w-]+)'/g],
  'the phone': [readFileSync(join(root, 'apps/mobile/src/languages.ts'), 'utf8'), /value: '([\w-]+)'/g],
  'the invitation': [readFileSync(join(root, 'apps/join/page.js'), 'utf8').match(/LANGUAGES = \[([^\]]*)\]/)?.[1] ?? '', /'([\w-]+)'/g],
  'the notices of the phone': [readFileSync(join(root, 'apps/mobile/src/notices.ts'), 'utf8'), /^ {2}'?([\w-]+)'?: \{$/gm],
};
const all = ['en', ...languages];
const unwritten = new Set();
for (const [place, [text, pattern]] of Object.entries(lists)) {
  const listed = [...text.matchAll(pattern)].map(([, code]) => code);
  for (const code of all) if (!listed.includes(code)) problems.push(`${code}, not in the list of ${place}`);
  for (const code of listed) if (!all.includes(code)) unwritten.add(code);
}

if (unwritten.size) problems.push(`In the lists but without texts: ${[...unwritten].join(', ')}`);

if (problems.length) {
  console.error(problems.join('\n'));
  process.exit(1);
}
console.log(
  `Texts complete in ${all.length} languages: ${Object.keys(en).length} of the interface, ${found.size} of the core, ${Object.keys(enMobile).length} of the phone and ${Object.keys(enJoin).length} of the invitation.`,
);
