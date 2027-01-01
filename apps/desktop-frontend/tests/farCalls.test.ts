import assert from 'node:assert/strict';
import { test } from 'node:test';

import { deviceOf, farCall, farId, GUESTS, isFar, isShared, permissionsOf, serverOf } from '../src/farCalls.ts';

test('a server of another device has its own id', () => {
  for (const [device, server] of [[1, 1], [37, 912], [GUESTS + 4, 15]] as const) {
    const id = farId(device, server);
    assert.ok(isFar(id) && Number.isSafeInteger(id));
    assert.deepEqual([deviceOf(id), serverOf(id)], [device, server]);
    assert.equal(isShared(id), device >= GUESTS);
  }
  assert.ok(!isFar(1) && !isFar(null) && !isShared(1));
});

test('what a page asks goes to that device, with the id it has there', () => {
  const ask = (command: string, args: Record<string, unknown> = {}) => farCall(command, farId(2, 7), args);
  assert.deepEqual(ask('stop_server', { force: true })?.request, { do: 'power', action: 'kill', server: 7 });
  assert.equal(ask('stop_server', { force: true })?.device, 2);
  assert.deepEqual(ask('delete_schedule', { serverId: -1, scheduleId: 3 })?.request, { do: 'deleteTask', id: 3, server: 7 });
  const written = ask('write_file', { path: 'a.yml', text: 'x', revision: 'r1' });
  assert.deepEqual(written?.read('r2'), { text: 'x', revision: 'r2', editable: true });
  assert.deepEqual(ask('list_files', { folder: '' })?.read({ entries: [1], total: 1 }), [1]);
});

test('what only this PC can do is never asked', () => {
  for (const command of ['delete_server', 'open_server_dir', 'upload_files', 'constructor', 'toString']) {
    assert.equal(farCall(command, farId(1, 1), {}), null);
  }
});

test('the start options go back without what was not told', () => {
  const there = { ramMb: 2048, preset: 'g1', cpuCores: null, reserveRam: false, autoStart: true, restartOnCrash: false, sleepAfter: 0, hasCustom: true, totalMb: 8000, cores: 8 };
  const { ramMb, recommendedJava: _, ...startup } = farCall('get_startup', farId(1, 1), {})?.read(there) as Record<string, unknown>;
  const sent = farCall('save_startup', farId(1, 1), { ramMb, startup })?.request.startup as Record<string, unknown>;
  assert.deepEqual(Object.keys(sent).sort(), ['autoStart', 'cpuCores', 'preset', 'ramMb', 'reserveRam', 'restartOnCrash', 'sleepAfter', 'sleepTexts']);
  assert.equal(sent.sleepTexts, null);
});

test('a guest has each permission apart', () => {
  assert.deepEqual(permissionsOf('admin', { may: ['console'] }), ['console']);
  assert.deepEqual(permissionsOf('view'), []);
  assert.ok(permissionsOf('admin').includes('files') && !permissionsOf('moderate').includes('files'));
});
