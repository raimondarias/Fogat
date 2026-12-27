import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';

import { ask, bedrockLink, canPack, fileName, lookUp, makePack, orbiontLink, packIndex, readLink, tidy } from '../invite.js';

const invitation = {
  name: 'Los panas ñ 🎮',
  kind: 'Fabric',
  version: '1.21.1',
  loader: '0.16.9',
  java: 'mine.xero.lol',
  bedrock: null,
  mods: ['AANobbMI'],
  others: ['My mod'],
};
const encoded = (value) => `#=${Buffer.from(JSON.stringify(value)).toString('base64url')}`;

test('a link carries a name or the whole invitation', () => {
  assert.deepEqual(readLink('#my-server'), { name: 'my-server' });
  assert.deepEqual(readLink(encoded(invitation)), { invitation });
  for (const bad of ['', '#', '#a', '#UPPER', '#evil.com/x', '#-abc', '#=', '#=%%%', '#=e30', encoded({ ...invitation, kind: 'Bank' })]) {
    assert.equal(readLink(bad), null, bad);
  }
});

test('what does not have the right form does not pass', () => {
  const clean = tidy({
    ...invitation,
    name: `a\u202eb\n${'x'.repeat(200)}`,
    loader: '"><script>',
    java: 'javascript:alert(1)',
    bedrock: 'a b',
    mods: ['AANobbMI', 'AANobbMI', '../../x', 7, null],
    others: [{}, ''],
    extra: 1,
  });
  assert.equal(clean.name.length, 80);
  assert.ok(clean.name.startsWith('abx'));
  assert.deepEqual([clean.loader, clean.java, clean.bedrock], [null, null, null]);
  assert.deepEqual([clean.mods, clean.others, clean.extra], [['AANobbMI'], [], undefined]);
});

test('says when a server is off', async () => {
  const answering = (status, body) => async (url) => {
    assert.equal(url, 'https://mine.xero.lol/invite.json');
    return new Response(body, { status });
  };
  assert.equal(await ask('mine', answering(404, '')), null);
  assert.equal((await ask('mine', answering(200, JSON.stringify(invitation)))).name, invitation.name);
  await assert.rejects(ask('mine', answering(502, '')));
});

const file = (name, url = `https://cdn.modrinth.com/data/a/versions/b/${name}`) => ({
  url,
  filename: name,
  primary: true,
  size: 10,
  hashes: { sha1: 'a'.repeat(40), sha512: 'b'.repeat(128) },
});

test('only the mods of players, and only files of Modrinth', async () => {
  const versions = [
    { id: 'aaaaaaaa', project_id: 'both', files: [file('both.jar')] },
    { id: 'bbbbbbbb', project_id: 'server', files: [file('server.jar')] },
    { id: 'cccccccc', project_id: 'both', files: [file('evil.jar', 'https://evil.example/evil.jar')] },
    { id: 'dddddddd', project_id: 'both', files: [file('../../evil.jar')] },
  ];
  const projects = [
    { id: 'both', title: 'Both', client_side: 'required', icon_url: 'https://evil.example/x.png' },
    { id: 'server', title: 'Server', client_side: 'unsupported' },
  ];
  const get = async (url) => new Response(JSON.stringify(url.includes('/versions?') ? versions : projects));
  const { mods, gone } = await lookUp(['aaaaaaaa', 'bbbbbbbb', 'cccccccc', 'dddddddd', 'eeeeeeee'], get);
  assert.deepEqual(mods.map((m) => [m.title, m.icon, m.file.filename]), [['Both', null, 'both.jar']]);
  assert.equal(gone, 1);
});

test('the modpack is a zip that others can read', async () => {
  const mods = [{ title: 'Both', icon: null, file: file('both ñ.jar') }];
  const bytes = Buffer.from(await makePack(invitation, mods).arrayBuffer());
  const path = join(mkdtempSync(join(tmpdir(), 'fogat-pack-')), 'pack.mrpack');
  writeFileSync(path, bytes);
  execFileSync('unzip', ['-tq', path]);
  const inside = JSON.parse(execFileSync('unzip', ['-p', path, 'modrinth.index.json'], { encoding: 'utf8' }));
  assert.deepEqual(inside, packIndex(invitation, mods));
  assert.deepEqual(inside.dependencies, { minecraft: '1.21.1', 'fabric-loader': '0.16.9' });
  assert.equal(inside.files[0].path, 'mods/both ñ.jar');
});

test('names of files, and links for Bedrock', () => {
  assert.equal(fileName('A: b/c?.exe'), 'A b c exe.mrpack');
  assert.equal(fileName('...'), 'Fogat.mrpack');
  assert.equal(bedrockLink('a|b & c', 'x.xero.lol:19132'), 'minecraft://?addExternalServer=a%20b%20%26%20c|x.xero.lol:19132');
  assert.ok(canPack(invitation) && !canPack({ ...invitation, loader: null }) && !canPack({ ...invitation, kind: 'Paper' }));
});

test('Orbiont gets the same link, if it can do something with it', () => {
  assert.equal(orbiontLink(invitation, '#mine'), 'orbiont://join/mine');
  const whole = encoded(invitation);
  assert.equal(orbiontLink(invitation, whole), `orbiont://join/${whole.slice(1)}`);
  assert.equal(orbiontLink({ ...invitation, java: null }, '#mine'), null);
  assert.equal(orbiontLink({ ...invitation, loader: null }, '#mine'), null);
  assert.equal(orbiontLink({ ...invitation, kind: 'Paper', loader: null }, '#mine'), 'orbiont://join/mine');
  assert.equal(orbiontLink(invitation, `#=${'a'.repeat(1800)}`), null);
});
