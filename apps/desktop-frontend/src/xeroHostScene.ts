import { pixelText, pixelWidth } from './pixelFont';
import type { Paint } from './pixelScenes';

/** XeroHost's banner: a small world where day and night go by and somebody is
 * always playing, with the mark as its monument. Drawn by code. */
export const XERO_HEIGHT = 104;
/** In low windows, without what it says. */
export const XERO_LOW_HEIGHT = 78;
/** Only landscape, for the outline to bite. */
const MARGIN = 5;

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

/** Frames of a whole round: the blades come together, shine and rest. */
const ROUND = 96;
const JOIN = 12;

function mark(paint: Paint, x: number, y: number, step: number) {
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

const SKIES = [
  ['#4a9fdc', '#6db6ea', '#9bd0f2'],
  ['#6a3a63', '#b3524f', '#ec8a4a'],
  ['#0c0f24', '#141a38', '#1f2850'],
  ['#3a3a72', '#8a5a86', '#e79a86'],
] as const;
/** Frames of each part of the day. */
const PART = 55;
const DARK = '#0f0a10';

/** A number from 0 to 99, the same every time for the same place. */
function chance(a: number, b: number): number {
  let mixed = Math.imul(a + 1, 73856093) ^ Math.imul(b + 1, 19349663);
  mixed = Math.imul(mixed ^ (mixed >>> 13), 1540483477);
  return ((mixed ^ (mixed >>> 15)) >>> 0) % 100;
}

function disc(paint: Paint, cx: number, cy: number, radius: number, color: string) {
  for (let dy = -radius; dy <= radius; dy++) {
    const half = Math.floor(Math.sqrt(radius * radius - dy * dy + radius / 2));
    paint(cx - half, cy + dy, half * 2 + 1, 1, color);
  }
}

function heavens(paint: Paint, width: number, time: number, part: number, frame: number) {
  const sky = SKIES[part] ?? SKIES[0];
  const night = part === 2;
  paint(0, -MARGIN, width, MARGIN, sky[0]);
  sky.forEach((color, i) => {
    paint(0, i * 23, width, i === 2 ? 40 : 24, color);
    if (i) for (let x = 0; x < width; x += 2) paint(x, i * 23 - 1, 1, 1, color);
  });
  if (part) {
    for (let i = 0; i < 34; i++) {
      if (!night && i % 3) continue;
      const twinkles = (i + (frame >> 3)) % 9 === 0;
      paint((chance(i, 5) * width) / 100, (chance(i, 11) * 60) / 100, 1, 1, twinkles ? '#ffffff' : '#aab3e6');
    }
  }
  // The sun crosses the first half of the round and the moon the second.
  const way = (time % (PART * 2)) / (PART * 2);
  const x = Math.round(way * (width + 20)) - 10;
  const y = Math.round(42 - Math.sin(way * Math.PI) * 20);
  if (time < PART * 2) {
    disc(paint, x, y, 7, '#ffe9a0');
    disc(paint, x, y, 5, '#fff6d0');
  } else {
    disc(paint, x, y, 6, '#e8ecff');
    paint(x - 2, y - 2, 2, 2, '#b9c0e0');
    paint(x + 2, y + 1, 2, 2, '#b9c0e0');
  }
  for (const [from, top, pace] of [[0, 15, 5], [90, 24, 8]] as const) {
    const left = Math.floor((from + frame / pace) % (width + 30)) - 26;
    const color = night ? '#2c376a' : '#ffffff';
    paint(left + 4, top, 12, 2, color);
    paint(left, top + 2, 22, 3, color);
  }
}

function island(paint: Paint, middle: number, top: number, night: boolean, lit: boolean) {
  for (let i = 0; i < 7; i++) {
    const wide = Math.floor(92 - i * i * 1.8);
    paint(middle - (wide >> 1), top + 8 + i * 2, wide, 2, i % 2 ? '#5d4330' : '#6b4d36');
  }
  for (let i = 0; i < 12; i++) paint(middle - 38 + ((i * 31) % 74), top + 9 + ((i * 7) % 9), 2, 1, '#8b8f9a');
  const grass = night ? '#3f7a45' : '#5fae53';
  paint(middle - 47, top + 3, 94, 5, grass);
  paint(middle - 47, top + 3, 94, 1, night ? '#5c9a5a' : '#8bd06f');
  for (let x = -46; x < 46; x += 5) paint(middle + x, top + 8, 2, 1 + ((x + 60) % 3), grass);
  for (const side of [-42, 32]) {
    const x = middle + side;
    paint(x + 4, top - 4, 2, 7, '#5b3d25');
    paint(x, top - 11, 10, 7, '#2f7d44');
    paint(x + 2, top - 15, 6, 4, '#3f9a55');
    paint(x + 2, top - 10, 2, 2, '#58b86b');
  }
  paint(middle - 14, top, 28, 3, '#3a3f4d');
  paint(middle - 14, top, 28, 1, '#565d70');
  const house = middle - 30;
  paint(house + 2, top - 5, 12, 8, '#b98a56');
  paint(house, top - 8, 16, 3, '#a5282c');
  paint(house + 2, top - 10, 12, 2, '#c4343a');
  paint(house + 4, top - 3, 3, 3, lit ? '#ffd36b' : '#9fc6dc');
  paint(house + 9, top - 3, 3, 6, '#6b4326');
}

/** Somebody who comes and goes. */
function player(paint: Paint, middle: number, top: number, frame: number) {
  const walk = (frame >> 1) % 60;
  const x = middle + 16 + (walk < 30 ? walk >> 1 : 30 - (walk >> 1));
  paint(x, top - 5, 3, 3, '#e0a878');
  paint(x, top - 5, 3, 1, '#4a2f1c');
  paint(x, top - 2, 3, 3, '#e23b32');
  paint(x + (frame & 2 ? 0 : 1), top + 1, 1, 2, '#2b3a6b');
  paint(x + 2, top + 1, 1, 2, '#2b3a6b');
}

function centered(paint: Paint, text: string, middle: number, y: number, color: string) {
  const x = middle - Math.floor(pixelWidth(text) / 2);
  pixelText(paint, text, x, y + 1, '#000000');
  pixelText(paint, text, x, y, color);
}

/**
 * The outline is bitten: blocks missing along the four sides, more of them at
 * the corners, so it melts into whatever is behind instead of having a border.
 */
function bite(erase: (x: number, y: number, w: number, h: number) => void, width: number, height: number) {
  const BLOCK = 2;
  const depth = (at: number, length: number, side: number) => {
    // Bites of several blocks, some deep, and a softer noise over them.
    const wide = chance(Math.floor(at / 5), side);
    const base = wide > 78 ? 3 : wide > 45 ? 1 : 0;
    const corner = Math.max(0, 4 - Math.min(at, length - 1 - at));
    return base + (chance(at, side + 9) > 60 ? 1 : 0) + corner;
  };
  const side = (length: number, id: number, most: number, cut: (at: number, deep: number) => void) => {
    const blocks = Math.ceil(length / BLOCK);
    for (let at = 0; at < blocks; at++) {
      const middle = Math.min(at, blocks - 1 - at) > 8;
      const deep = Math.min(depth(at, blocks, id), middle ? most : 9);
      for (let i = 0; i < deep; i++) cut(at * BLOCK, i * BLOCK);
      // Loose holes a little further in.
      if (chance(at, id + 21) > 72 && (deep < most || !middle)) cut(at * BLOCK, (deep + 1) * BLOCK);
    }
  };
  side(width, 1, 3, (at, deep) => erase(at, deep, BLOCK, BLOCK));
  side(width, 2, 3, (at, deep) => erase(at, height - BLOCK - deep, BLOCK, BLOCK));
  side(height, 3, 5, (at, deep) => erase(deep, at, BLOCK, BLOCK));
  side(height, 4, 5, (at, deep) => erase(width - BLOCK - deep, at, BLOCK, BLOCK));
}

/** `still` is for whoever prefers no movement: everything in its place. */
export function drawXeroHost(
  context: CanvasRenderingContext2D,
  /** Nothing when the page writes it over the drawing. */
  says: readonly [string, string] | null,
  frame: number,
  still = false,
): void {
  const { width, height } = context.canvas;
  const paint: Paint = (x, y, w, h, color) => {
    context.fillStyle = color;
    context.fillRect(Math.floor(x), Math.floor(y) + MARGIN, w, h);
  };
  const now = still ? PART * 2 + 30 : frame;
  const time = now % (PART * 4);
  const part = Math.floor(time / PART);
  const middle = Math.floor(width / 2);
  heavens(paint, width, time, part, now);
  const top = 45 + (still ? 0 : ([0, 0, 1, 1][(frame >> 3) % 4] ?? 0));
  island(paint, middle, top, part === 2, part > 0);
  // The first round comes together; later ones only shine.
  const step = frame % ROUND;
  mark(paint, middle - 10, top - 22, still ? 60 : frame < ROUND ? step : Math.max(step, JOIN));
  player(paint, middle, top, still ? 0 : frame);
  const name = middle - 23;
  // Read as well over the day as over the night.
  for (const [dx, dy] of [[-1, 0], [1, 0], [0, -1], [0, 1], [1, 1], [-1, 1]] as const) {
    write(paint, 'XeroHost', name + dx, 5 + dy, '#0f0a10');
  }
  write(paint, 'Host', write(paint, 'Xero', name, 5, '#ffffff'), 5, '#ff2a22');
  if (height > XERO_LOW_HEIGHT) {
    paint(0, 69, width, height - 69, DARK);
    for (let x = 0; x < width; x += 2) paint(x, 68, 1, 1, DARK);
    if (says) {
      centered(paint, says[0], middle, 72, '#ffffff');
      centered(paint, says[1], middle, 82, '#ff4a40');
    }
  }
  bite((x, y, w, h) => context.clearRect(x, y, w, h), width, height);
}
