// Writes THIRD-PARTY.md: what Fogat is made with, and its licences.
import { execFileSync } from 'node:child_process';
import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('..', import.meta.url));
const parts = [];
const { packages } = JSON.parse(execFileSync('cargo', ['metadata', '--format-version', '1', '--locked'], { cwd: root, encoding: 'utf8', maxBuffer: 1 << 28 }));
for (const { name, version, license, repository, source, manifest_path } of packages) {
  if (source) parts.push({ name, version, license, link: repository, folder: dirname(manifest_path) });
}
// What the interface takes from npm; tools that only build it are not in Fogat.
const lock = JSON.parse(readFileSync(join(root, 'package-lock.json'), 'utf8')).packages;
const seen = new Set();
function follow(name) {
  const at = `node_modules/${name}`;
  if (seen.has(name) || !lock[at] || lock[at].link) return;
  seen.add(name);
  const folder = join(root, at);
  const own = JSON.parse(readFileSync(join(folder, 'package.json'), 'utf8'));
  parts.push({ name, version: own.version, license: own.license, link: own.repository?.url?.replace(/^git\+/, '').replace(/\.git$/, ''), folder });
  Object.keys(lock[at].dependencies ?? {}).forEach(follow);
}
for (const app of ['desktop-frontend', 'mobile']) Object.keys(lock[`apps/${app}`]?.dependencies ?? {}).forEach(follow);

const texts = new Map();
const lines = [];
for (const part of parts.sort((a, b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version))) {
  if (!part.license) console.warn(`No licence declared: ${part.name} ${part.version}`);
  lines.push(`- ${part.link ? `[${part.name}](${part.link})` : part.name} ${part.version}: ${part.license ?? 'see its text below'}`);
  if (!existsSync(part.folder)) continue;
  for (const file of readdirSync(part.folder).filter((f) => /^(licen[cs]e|copying|notice)/i.test(f) && !/\.(rs|js|html)$/.test(f))) {
    let text;
    try {
      text = readFileSync(join(part.folder, file), 'utf8').replaceAll('\r\n', '\n').trim();
    } catch {
      continue;
    }
    const key = text.replace(/\s+/g, ' ');
    if (!texts.has(key)) texts.set(key, { text, of: [] });
    texts.get(key).of.push(part.name);
  }
}
const licences = [...texts.values()].map(({ text, of }) => `### ${[...new Set(of)].join(', ')}\n\n~~~text\n${text}\n~~~`);
writeFileSync(
  join(root, 'THIRD-PARTY.md'),
  `# Third-party software

Fogat is made with the work of others. Made by \`scripts/third-party.mjs\`.

The interface includes components and icons from Modrinth's open source code (GPL-3.0), through
[Orbiont](https://github.com/XeroHost/orbiont). Their notices are in \`packages/ui/COPYING.md\` and
\`packages/assets/COPYING.md\`.

Fogat downloads Java (Eclipse Temurin), servers, mods and plugins from their own sites when asked to;
they are not part of it and have their own licences.
On a Mac, the official Bedrock server runs in a small Linux that is downloaded the same way, made by
\`scripts/build-guest.mjs\`; its README says where the source code of each part is.

## Packages

${lines.join('\n')}

## Licence texts

${licences.join('\n\n')}
`,
);
console.log(`${parts.length} packages, ${texts.size} texts`);
const odd = parts.filter(({ license }) => !/MIT|Apache-2|BSD|ISC|Zlib|MPL-2|Unlicense|CC0|0BSD|CDLA-Permissive|Unicode|GPL-3|BSL-1/.test(license ?? ''));
if (odd.length) console.log('To look at:', odd.map((p) => `${p.name} (${p.license})`).join(', '));
