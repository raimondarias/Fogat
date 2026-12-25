// Checks that every message the Rust side can show has its Spanish
// translation in locales/backend.es.json, and that both languages match.
// `--list` prints the messages found.
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('..', import.meta.url));
const locales = join(root, 'apps/desktop-frontend/src/locales');
const json = (name) => JSON.parse(readFileSync(join(locales, name), 'utf8'));

// Looks like a sentence but is not shown: SQL, paths, what Minecraft prints.
const notShown =
  /^#|^(SELECT|UPDATE|INSERT|CREATE|DELETE|PRAGMA|ALTER) |^C:\\|^(Done \(|Saved the (game|world)|You have( not)?|No reason given|System chat: |This crash report has|Encountered an unexpected|Failed to start the minecraft|Salir de \{\}$)/;

const found = new Set();
for (const dir of ['crates/fogat-core/src', 'crates/fogat-tunnel/src', 'apps/desktop/src-tauri/src']) {
  for (const file of readdirSync(join(root, dir)).filter((name) => name.endsWith('.rs'))) {
    const code = readFileSync(join(root, dir, file), 'utf8')
      .replaceAll('\r\n', '\n')
      .split('#[cfg(test)]\nmod tests')[0]
      .replace(/^\s*\/\/.*$/gm, '')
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
const backend = json('backend.es.json');
const holes = (text) => text.split('{}').length;
for (const text of found) if (!(text in backend)) problems.push(`Sin traducir: ${text}`);
for (const [text, translated] of Object.entries(backend)) {
  if (!found.has(text)) problems.push(`Ya no se usa: ${text}`);
  if (holes(text) !== holes(translated)) problems.push(`Variables distintas: ${text}`);
}
const [en, es] = [json('en.json'), json('es.json')];
const names = (text) => (text.match(/\{\w+\}/g) ?? []).sort().join();
for (const key of new Set([...Object.keys(en), ...Object.keys(es)])) {
  if (!(key in en) || !(key in es)) problems.push(`Falta en un idioma: ${key}`);
  else if (names(en[key]) !== names(es[key])) problems.push(`Variables distintas: ${key}`);
}
if (problems.length) {
  console.error(problems.join('\n'));
  process.exit(1);
}
console.log(`Textos completos: ${Object.keys(en).length} de interfaz y ${found.size} del núcleo.`);
