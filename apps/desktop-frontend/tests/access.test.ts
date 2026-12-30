import assert from 'node:assert/strict';
import { test } from 'node:test';

import { isDiscordId, PERMISSIONS, PROFILES, profileOf } from '../src/access.ts';

test('a profile is known by its permissions, in any order', () => {
  assert.equal(profileOf(['players', 'power', 'console']), 'moderator');
  assert.equal(profileOf([...PROFILES.developer]), 'developer');
  assert.equal(profileOf([...PERMISSIONS]), 'admin');
  assert.equal(profileOf(['power']), 'custom');
  assert.equal(profileOf([]), 'custom');
});

test('only the administrator reaches everything', () => {
  assert.ok(!PROFILES.moderator.some((one) => ['command', 'content', 'files'].includes(one)));
});

test('a Discord id is a long number', () => {
  assert.ok(isDiscordId(' 123456789012345678 '));
  for (const bad of ['', 'lumi', '1234567890123456', '123456789012345678901', '12345678901234567a']) assert.ok(!isDiscordId(bad), bad);
});
