// Writes the list of builds of Chorus that Fogat reads, from the files that
// `gh workflow run ci.yml -f chorus=<commit>` left.
//
//   node scripts/chorus-list.mjs <folder with the files> <commit> <Minecraft version> [chorus.json]
//
// The files go in `chorus-<commit, 7 letters>` of catalog.xero.lol/files and the
// list beside that folder, always after them. The builds that the list already
// had stay below: servers made with them can be installed again.
import { createHash } from 'node:crypto';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const [folder, commit, minecraft, list = 'chorus.json'] = process.argv.slice(2);
if (!folder || !/^[0-9a-f]{40}$/.test(commit ?? '') || !/^[\d.]+$/.test(minecraft ?? '')) {
  throw new Error('node scripts/chorus-list.mjs <folder> <whole commit> <Minecraft version> [chorus.json]');
}
const files = Object.fromEntries(
  ['linux-x86_64', 'windows-x86_64.exe', 'macos-x86_64', 'macos-aarch64'].map((name) => {
    const body = readFileSync(join(folder, `chorus-${name}`));
    return [name, { size: body.length, sha256: createHash('sha256').update(body).digest('hex') }];
  }),
);
const short = commit.slice(0, 7);
const before = existsSync(list) ? JSON.parse(readFileSync(list, 'utf8')).builds : [];
const builds = [{ minecraft, commit: short, files }, ...before.filter((one) => one.commit !== short)];
writeFileSync(list, `${JSON.stringify({ builds }, null, 2)}\n`);
console.log(`${builds.length} builds`);
