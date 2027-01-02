// Turns what GitHub built for a tag into a draft of its release: signs the
// updates and the APK with the keys of this Mac, which are never on GitHub,
// and adds what installed copies read to update themselves.
//
//   node scripts/release.mjs v0.1.0-beta <notes.md> [folder]
//
// When GitHub has no Mac free, `folder` has the .dmg and the .app.tar.gz built
// on this one from the same commit. There is no iPhone app then.
//
// The draft is not visible to anyone until it is published by hand.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { copyFileSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('..', import.meta.url));
const run = (program, args, options = {}) => execFileSync(program, args, { cwd: root, encoding: 'utf8', ...options });
const stop = (text) => {
  console.error(text);
  process.exit(1);
};

const [tag, notesFile, macHere] = process.argv.slice(2);
if (!/^v\d+\.\d+\.\d+(-\w+)?$/.test(tag ?? '') || !notesFile) stop('Use: node scripts/release.mjs v1.2.3 <notes.md>');
const { version } = JSON.parse(readFileSync(join(root, 'apps/desktop/src-tauri/tauri.conf.json'), 'utf8'));
if (tag.slice(1).split('-')[0] !== version) stop(`The app says it is ${version}, not ${tag}.`);
const notes = readFileSync(notesFile, 'utf8').trim();

const commit = run('git', ['rev-list', '-n1', tag]).trim();
const repo = run('gh', ['repo', 'view', '--json', 'nameWithOwner', '-q', '.nameWithOwner']).trim();
// One run for each version: everything in it has to be right.
const [build] = JSON.parse(run('gh', ['run', 'list', '--workflow', 'ci.yml', '--commit', commit, '--limit', '1', '--json', 'databaseId,status,conclusion']));
if (!build) stop(`GitHub has not built ${tag}: gh workflow run ci.yml`);
if (build.status !== 'completed') stop('GitHub is still building it.');
const { jobs } = JSON.parse(run('gh', ['run', 'view', String(build.databaseId), '--json', 'jobs']));
// The one of Chorus is not part of a release.
if (jobs.some((job) => job.conclusion !== 'success' && !job.name.startsWith('chorus') && !(macHere && job.name === 'macos'))) stop(`The build has problems. To repeat only what failed: gh run rerun ${build.databaseId} --failed`);

const work = mkdtempSync(join(tmpdir(), 'fogat-release-'));
const from = join(work, 'built');
const out = join(work, 'release');
mkdirSync(out);
run('gh', ['run', 'download', String(build.databaseId), '--dir', from], { stdio: 'inherit' });

if (macHere) {
  mkdirSync(join(from, 'installers-macos'), { recursive: true });
  for (const file of readdirSync(macHere)) copyFileSync(join(macHere, file), join(from, 'installers-macos', file));
}

/** Takes the only file that ends like this, with the name it is published with. */
function take(folder, ending, name) {
  const found = readdirSync(join(from, folder)).filter((file) => file.endsWith(ending));
  if (found.length !== 1) stop(`${folder}: ${found.length} files end in ${ending}.`);
  renameSync(join(from, folder, found[0]), join(out, name));
  return name;
}
const windows = take('installers-windows', '-setup.exe', `Fogat_${version}_windows_x64-setup.exe`);
take('installers-macos', '.dmg', `Fogat_${version}_macos_universal.dmg`);
const mac = take('installers-macos', '.app.tar.gz', `Fogat_${version}_macos_universal.app.tar.gz`);
const appImage = take('installers-linux', '.AppImage', `Fogat_${version}_linux_x86_64.AppImage`);
const deb = take('installers-linux', '.deb', `Fogat_${version}_linux_amd64.deb`);
const rpm = take('installers-linux', '.rpm', `Fogat_${version}_linux_x86_64.rpm`);
if (!macHere) take('unsigned-ipa', '.ipa', `Fogat_${version}_ios_unsigned.ipa`);
run('sh', ['scripts/sign-apk.sh', join(from, 'unsigned-apk'), join(out, `Fogat_${version}_android.apk`)], { stdio: 'inherit' });

const password = run('security', ['find-generic-password', '-s', 'fogat-update-signing', '-w']).trim();
function signed(name) {
  const file = join(out, name);
  run(join(root, 'node_modules/.bin/tauri'), ['signer', 'sign', '--app-version', version, file], {
    env: {
      ...process.env,
      TAURI_SIGNING_PRIVATE_KEY_PATH: join(homedir(), '.fogat-signing/updates.key'),
      TAURI_SIGNING_PRIVATE_KEY_PASSWORD: password,
    },
  });
  const signature = readFileSync(`${file}.sig`, 'utf8').trim();
  renameSync(`${file}.sig`, join(work, `${name}.sig`));
  return { signature, url: `https://github.com/${repo}/releases/download/${tag}/${name}` };
}
const forMac = signed(mac);
const latest = {
  version,
  notes,
  pub_date: new Date().toISOString(),
  platforms: {
    'windows-x86_64': signed(windows),
    'darwin-aarch64': forMac,
    'darwin-x86_64': forMac,
    'linux-x86_64': signed(appImage),
    'linux-x86_64-deb': signed(deb),
    'linux-x86_64-rpm': signed(rpm),
  },
};
writeFileSync(join(out, 'latest.json'), `${JSON.stringify(latest, null, 2)}\n`);

const sums = readdirSync(out).sort().map((name) => `${createHash('sha256').update(readFileSync(join(out, name))).digest('hex')}  ${name}`);
writeFileSync(join(out, 'SHA256SUMS.txt'), `${sums.join('\n')}\n`);

const files = readdirSync(out).map((name) => join(out, name));
run('gh', ['release', 'create', tag, '--verify-tag', '--draft', '--title', `Fogat ${tag.slice(1)}`, '--notes-file', notesFile, ...files], { stdio: 'inherit' });
console.log(`${sums.join('\n')}\n\nDraft ready. Files: ${out}`);
