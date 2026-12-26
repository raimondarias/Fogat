import assert from 'node:assert/strict';
import { test } from 'node:test';

import { merge, secondsOn, seriesOf, type MetricRow } from '../src/metrics.ts';

const NOW = 1_000_000;
const row = (at: number, cpu: number, seconds = 10): MetricRow => ({
  at, seconds, cpu, cpuMax: cpu + 5, memory: 1000, memoryMax: 1100, players: 1, storage: 500,
});
const steady = (from: number, to: number, cpu = 20) =>
  Array.from({ length: (to - from) / 10 }, (_, index) => row(from + index * 10, cpu));

test('what is new replaces the row under way', () => {
  const rows = [row(NOW - 20, 1), row(NOW - 10, 2)];
  assert.deepEqual(merge(rows, [row(NOW - 10, 8), row(NOW, 3)], false, NOW).map((r) => r.cpu), [1, 8, 3]);
  assert.equal(merge(rows, [], false, NOW), rows);
  assert.deepEqual(merge(rows, [], true, NOW), []);
});

test('every period comes from the same rows', () => {
  const rows = steady(NOW - 1800, NOW);
  for (const range of ['1h', '6h', '12h', '1d'] as const) {
    const { places, total } = seriesOf(rows, 'cpu', range, NOW);
    assert.equal(total?.avg, 20);
    assert.equal(total?.max, 25);
    assert.equal(places.at(-1)?.avg, 20, 'it is on now');
    assert.equal(places[0]?.avg, 0, 'it was off');
    assert.equal(secondsOn(rows, range, NOW), 1800);
  }
});

test('goes down to 0 when it is off, but not for a late measure', () => {
  const rows = [...steady(NOW - 3000, NOW - 2000), ...steady(NOW - 1980, NOW - 1000)];
  const { places } = seriesOf(rows, 'cpu', '1h', NOW);
  const at = (time: number) => places.find((place) => place.at === time)?.avg;
  assert.equal(at(NOW - 2000), undefined, 'the line goes on over it');
  assert.equal(at(NOW - 900), 0);
  assert.equal(places.at(-1)?.avg, 0);
});

test('minutes of older hours leave no holes, and the storage stays', () => {
  const rows = Array.from({ length: 240 }, (_, index) => row(NOW - 40 - 14_400 - 3600 + index * 60, 30, 50));
  const { places } = seriesOf(rows, 'cpu', '6h', NOW);
  const on = places.filter((place) => place.at > NOW - 17_000 && place.at < NOW - 4000);
  assert.ok(on.length > 200 && on.every((place) => place.avg === 30));
  assert.equal(seriesOf(rows, 'storage', '1h', NOW).places.at(-1)?.avg, 500);
  assert.deepEqual(seriesOf([], 'storage', '1h', NOW).places, []);
});
