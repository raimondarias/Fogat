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
  /^#|^<!doctype |^HTTP\/1\.1 |^(GET|POST) \/|^(SELECT|UPDATE|INSERT|CREATE|DELETE|PRAGMA|ALTER) |^C:\\|^(Done \(|Saved the (game|world)|You have( not)?|No reason given|System chat: |Player (dis)?connected: |Data saved\.$|Server started\.$|Bedrock level$|This crash report has|Encountered an unexpected|Failed to start the minecraft|(Salir de|Encerrar|Quitter|Esci da) \{\}$|\{\} beenden$|\{\} \{\} \{\} 1 20 true$|item replace entity |Could not reserve enough|Invalid maximum heap|Suspected Mod$|Fix: add |Asleep\. |The server is waking|You are not allowed on|The server did not say|The server could not be put|Profiler is now running$)/;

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
const languages = readdirSync(locales)
  .filter((name) => /^\w+\.json$/.test(name) && name !== 'en.json')
  .map((name) => name.replace('.json', ''));
const holes = (text) => text.split('{}').length;
const names = (text) => (text.match(/\{\w+\}/g) ?? []).sort().join();
const en = json('en.json');
for (const language of languages) {
  const backend = json(`backend.${language}.json`);
  for (const text of found) if (!(text in backend)) problems.push(`${language}, not translated: ${text}`);
  for (const [text, translated] of Object.entries(backend)) {
    if (!found.has(text)) problems.push(`${language}, no longer used: ${text}`);
    if (holes(text) !== holes(translated)) problems.push(`${language}, different variables: ${text}`);
  }
  const texts = json(`${language}.json`);
  for (const key of new Set([...Object.keys(en), ...Object.keys(texts)])) {
    if (!(key in en) || !texts[key]) problems.push(`${language}, missing: ${key}`);
    else if (names(en[key]) !== names(texts[key])) problems.push(`${language}, different variables: ${key}`);
  }
}
if (problems.length) {
  console.error(problems.join('\n'));
  process.exit(1);
}
console.log(
  `Texts complete in ${languages.length + 1} languages: ${Object.keys(en).length} of the interface and ${found.size} of the core.`,
);
