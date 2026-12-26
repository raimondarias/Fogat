/** The history of a server: it is asked for once, then only what is new is
 * added, and every period is worked out here from the same rows. */

export interface MetricRow {
  /** Its start, in seconds since 1970. */
  at: number;
  /** How long the server was on in it. */
  seconds: number;
  cpu: number;
  cpuMax: number;
  /** In MB, as everything below. */
  memory: number;
  memoryMax: number;
  players: number;
  storage: number | null;
}

export type MetricRange = '1h' | '6h' | '12h' | '1d';

/** How long each period is and what each point of its chart covers. */
export const PERIODS: Record<MetricRange, { seconds: number; step: number }> = {
  '1h': { seconds: 3600, step: 10 },
  '6h': { seconds: 6 * 3600, step: 60 },
  '12h': { seconds: 12 * 3600, step: 120 },
  '1d': { seconds: 24 * 3600, step: 300 },
};
/** Less than this without data is a measure that came late, not a server off. */
const LATE = 30;

/** The first new row replaces the one that was under way. */
export function merge(rows: MetricRow[], news: MetricRow[], whole: boolean, now: number): MetricRow[] {
  const first = news[0];
  if (whole || !first) return whole ? news : rows;
  const oldest = now - PERIODS['1d'].seconds - 60;
  return [...rows.filter((row) => row.at < first.at && row.at >= oldest), ...news];
}

export interface Place {
  at: number;
  avg: number;
  max: number;
}

export interface Series {
  places: Place[];
  /** While it was on; `null` without data. */
  total: { avg: number; max: number } | null;
}

export type Measure = 'cpu' | 'memory' | 'players' | 'storage';
const PEAK = { cpu: 'cpuMax', memory: 'memoryMax', players: 'players', storage: 'storage' } as const;

export const windowOf = (range: MetricRange, now: number) => ({ from: now - PERIODS[range].seconds, to: now });

export function secondsOn(rows: MetricRow[], range: MetricRange, now: number): number {
  const { from } = windowOf(range, now);
  return rows.reduce((sum, row) => (row.at >= from ? sum + row.seconds : sum), 0);
}

/** One unbroken line: 0 while the server was off, except for the storage,
 * which stays as it was. */
export function seriesOf(rows: MetricRow[], measure: Measure, range: MetricRange, now: number): Series {
  const { step } = PERIODS[range];
  const { from } = windowOf(range, now);
  const start = Math.ceil(from / step) * step;
  const sums = new Map<number, { sum: number; seconds: number; max: number }>();
  /** Where the known time ends before each slot, to tell a late measure. */
  const ends: { at: number; end: number }[] = [];
  const total = { sum: 0, seconds: 0, max: 0 };
  let before: number | null = null;
  for (const row of rows) {
    const value = row[measure];
    if (value === null) continue;
    if (row.at < start) {
      before = value;
      continue;
    }
    const max = row[PEAK[measure]] ?? value;
    const slot = Math.floor(row.at / step) * step;
    const found = sums.get(slot) ?? { sum: 0, seconds: 0, max: 0 };
    for (const one of [found, total]) {
      one.sum += value * row.seconds;
      one.seconds += row.seconds;
      one.max = Math.max(one.max, max);
    }
    sums.set(slot, found);
    // A row of a minute covers it whole, however long the server was on.
    ends.push({ at: row.at, end: row.at + (row.at < now - 3600 - 60 ? 60 : 10) });
  }
  const places: Place[] = [];
  let index = 0;
  let known = -Infinity;
  for (let at = start; at <= now; at += step) {
    while (ends[index] && ends[index]!.at < at) known = ends[index++]!.end;
    const found = sums.get(at);
    if (found) places.push({ at, avg: found.sum / found.seconds, max: found.max });
    else if (measure === 'storage') {
      const last = places.at(-1)?.avg ?? before;
      if (last !== null) places.push({ at, avg: last, max: last });
    } else {
      const next = Math.min(ends[index]?.at ?? now, now);
      if (next - known >= LATE) places.push({ at, avg: 0, max: 0 });
    }
  }
  return { places, total: total.seconds ? { avg: total.sum / total.seconds, max: total.max } : null };
}
