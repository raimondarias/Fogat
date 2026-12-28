import assert from 'node:assert/strict';
import test from 'node:test';

import { maskSensitive, privateValue, streamerMode } from '../src/composables/privacy.ts';

test('streamer mode masks addresses, paths, links and IPs', () => {
  streamerMode.value = true;
  assert.equal(
    maskSensitive('join mine.xero.lol or 192.168.1.5, see /Users/ana/servers/world and https://mine.playit.gg'),
    'join •••••• or •••.•••.•••.•••, see •••••• and https://••••••',
  );
  assert.equal(maskSensitive('C:\\Users\\ana\\server'), '••••••');
  assert.equal(privateValue('Alice'), '••••••••');
  assert.equal(privateValue(''), '');
});

test('nothing is hidden when streamer mode is off', () => {
  streamerMode.value = false;
  const text = 'join mine.xero.lol at /Users/ana/server';
  assert.equal(maskSensitive(text), text);
  assert.equal(privateValue('Alice'), 'Alice');
});
