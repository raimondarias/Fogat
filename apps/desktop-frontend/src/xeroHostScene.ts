import type { Paint } from './pixelScenes';

/** XeroHost's banner: its mark over a data center at night, drawn by code. */
export const XERO_WIDTH = 160;
export const XERO_HEIGHT = 58;

const RED = '#ff0000';
/** How far each column of a blade goes down. The mark is 20x22. */
const SLOPE = [0, 1, 1, 2, 3, 3, 4, 5];
const BLADE = 6;
export const MARK_WIDTH = 20;
export const MARK_HEIGHT = 22;

/** The four blades of the mark, as columns: x, y and which blade. */
const COLUMNS = SLOPE.flatMap((y, i) =>
  [i, MARK_WIDTH - 1 - i].flatMap((x, side) => [
    { x, y, blade: side },
    { x, y: MARK_HEIGHT - y - BLADE, blade: side + 2 },
  ]),
);

/** One path with the whole mark, for where it does not move. */
export const MARK_PATH = COLUMNS.map(({ x, y }) => `M${x} ${y}h1v${BLADE}h-1z`).join('');

const GLYPHS: Record<string, string[]> = {
  X: ['10001', '10001', '01010', '00100', '01010', '10001', '10001'],
  e: ['00000', '00000', '01110', '10001', '11111', '10000', '01111'],
  r: ['0000', '0000', '1011', '1100', '1000', '1000', '1000'],
  o: ['00000', '00000', '01110', '10001', '10001', '10001', '01110'],
  H: ['10001', '10001', '10001', '11111', '10001', '10001', '10001'],
  s: ['0000', '0000', '0111', '1000', '0110', '0001', '1110'],
  t: ['010', '010', '111', '010', '010', '010', '011'],
};

export function write(paint: Paint, text: string, x: number, y: number, color: string): number {
  for (const letter of text) {
    const rows = GLYPHS[letter] ?? [];
    rows.forEach((row, dy) => [...row].forEach((on, dx) => on === '1' && paint(x + dx, y + dy, 1, 1, color)));
    x += (rows[0]?.length ?? 0) + 1;
  }
  return x;
}

/** The same number every time for the same place. */
export const chance = (a: number, b: number) => (((a * 73856093) ^ (b * 19349663)) >>> 0) % 100;

export function rack(paint: Paint, x: number, frame: number) {
  paint(x, 6, 18, 41, '#0d0f14');
  paint(x + 1, 7, 16, 39, '#1b1e27');
  for (let unit = 0; unit < 7; unit++) {
    const y = 9 + unit * 5;
    paint(x + 2, y, 14, 4, '#262a36');
    paint(x + 2, y, 14, 1, '#323746');
    for (let slot = 0; slot < 4; slot++) paint(x + 3 + slot * 2, y + 2, 1, 1, '#11141b');
    // Each light has its own pace.
    const pace = 3 + (chance(x, unit) % 5);
    const busy = chance(Math.floor(frame / pace) + unit * 7, x) > 45;
    paint(x + 14, y + 2, 1, 1, busy ? '#3ddc84' : '#1d5a3a');
    paint(x + 12, y + 2, 1, 1, chance(Math.floor(frame / 2) + x, unit) > 65 ? '#ff4040' : '#5a1c20');
  }
}

/** Round halo in steps, with a dithered edge like the skies of the others. */
export function glow(paint: Paint, cx: number, cy: number, size: number) {
  const rings = [
    [size, '#1d0c12'],
    [size - 5, '#2c0e15'],
    [size - 10, '#40101a'],
  ] as const;
  for (const [radius, color] of rings) {
    for (let dy = -radius; dy <= radius; dy++) {
      const half = Math.round(Math.sqrt(radius * radius - dy * dy));
      paint(cx - half, cy + dy, half * 2, 1, color);
      if (dy % 2 === 0) {
        paint(cx - half - 2, cy + dy, 1, 1, color);
        paint(cx + half + 1, cy + dy, 1, 1, color);
      }
    }
  }
}

/** Frames of a whole round: the blades come together, shine and rest. */
const ROUND = 96;
const JOIN = 12;

export function mark(paint: Paint, x: number, y: number, step: number) {
  // From far to its place, slower at the end.
  const left = Math.max(0, 1 - step / JOIN);
  const away = Math.round(left * left * 46);
  const shine = step - JOIN - 4;
  for (const column of COLUMNS) {
    const side = column.blade % 2 ? 1 : -1;
    const height = column.blade > 1 ? 1 : -1;
    const px = x + column.x + side * away;
    const py = y + column.y + height * Math.round(away / 2);
    paint(px, py, 1, BLADE, RED);
    // A light from the top, a shadow below: it has some body.
    paint(px, py, 1, 1, '#ff5a4d');
    paint(px, py + BLADE - 1, 1, 1, '#b80006');
    for (let row = 0; row < BLADE; row++) {
      const at = column.x + column.y + row - shine * 2;
      if (shine >= 0 && at >= 0 && at < 4) paint(px, py + row, 1, 1, at === 0 || at === 3 ? '#ff9d94' : '#ffffff');
    }
  }
}

/** `still` is for whoever prefers no movement: everything in its place. */
export function drawXeroHost(paint: Paint, frame: number, still = false): void {
  const step = still ? 60 : frame % ROUND;
  // The first round comes together; later ones only shine.
  const joined = still || frame >= ROUND;
  paint(0, 0, XERO_WIDTH, XERO_HEIGHT, '#0f0a10');
  paint(0, 0, XERO_WIDTH, 4, '#17121b');
  for (let x = 0; x < XERO_WIDTH; x += 2) paint(x, 4, 1, 1, '#17121b');
  for (let x = 14; x < XERO_WIDTH - 10; x += 34) {
    paint(x, 2, 12, 1, '#6b2a33');
    paint(x + 2, 3, 8, 1, '#a33a44');
  }
  // Racks at both sides, whole or half hidden by the edge.
  for (const x of [2, 21, 121, 140]) rack(paint, x, still ? 5 : frame);
  // The floor and its reflections.
  paint(0, 47, XERO_WIDTH, 11, '#15101a');
  paint(0, 47, XERO_WIDTH, 1, '#2b1c28');
  for (let i = 0; i < 6; i++) paint(6 + i * 27, 50 + (i % 2) * 4, 18, 1, '#221722');

  const x = 70;
  const y = 7;
  const beat = joined || step > JOIN ? ([22, 23, 24, 23][Math.floor(step / 4) % 4] ?? 22) : 12 + Math.min(step, 10);
  glow(paint, 80, 18, beat);
  // Data that goes from the racks to the mark.
  for (const [row, delay] of [[14, 0], [22, 9], [30, 4]] as const) {
    paint(40, row, 24, 1, '#3a141b');
    paint(96, row, 24, 1, '#3a141b');
    const run = (step * 2 + delay * 3) % 30;
    if (run < 22) {
      paint(40 + run, row, 3, 1, '#ff6b5e');
      paint(117 - run, row, 3, 1, '#ff6b5e');
    }
  }
  mark(paint, x, y, joined ? Math.max(step, JOIN) : step);
  const start = 57;
  // On the floor, like a lit sign.
  paint(start - 4, 36, 54, 11, '#0f0a10');
  paint(start - 4, 36, 54, 1, '#42111a');
  const next = write(paint, 'Xero', start, 39, '#ffffff');
  write(paint, 'Host', next, 39, '#ff2a22');
  // Dust in the air, always rising.
  for (let i = 0; i < 9; i++) {
    const px = 44 + (chance(i, 3) * 71) / 100;
    const py = 46 - ((step + chance(i, 9)) % 46);
    if (!still) paint(Math.floor(px), py, 1, 1, i % 3 ? '#7a1f27' : '#ff5a4d');
  }
}
