import { pixelText, pixelWidth } from './pixelFont';
import type { Paint } from './pixelScenes';

/**
 * What is seen while Fogat opens: a camp at night whose fire grows with the
 * progress. It lives outside Vue, which is one of the things being loaded.
 */
const TICK = 60;
/** Enough to see the bar go by instead of a flash. */
const SHORTEST = 1600;

let frame = 0;
let shown = 0;
let goal = 12;
/** What is being done from each percentage on. */
const steps: [number, string][] = [];
let still = matchMedia('(prefers-reduced-motion: reduce)').matches || localStorage.getItem('fogat-calm') === 'true';
let began = 0;
let timer: ReturnType<typeof setInterval> | undefined;

const root = () => document.getElementById('loading');
const chance = (a: number, b: number) => (((a * 73856093) ^ (b * 19349663)) >>> 0) % 100;

const SKY = ['#0b0d18', '#10142a', '#171c3b', '#22264d', '#33305c'];

function pine(paint: Paint, x: number, ground: number, size: number, color: string, light: string) {
  paint(x - 1, ground - 4, 3, 4, '#1a1216');
  for (let i = 0; i < size; i++) {
    const half = 2 + (i % 4) * 2 + Math.floor(i / 4) * 2;
    paint(x - half, ground - 4 - (size - i) * 2, half * 2 + 1, 2, color);
    paint(x + half - 2, ground - 4 - (size - i) * 2, 2, 1, light);
  }
}

function ridge(paint: Paint, width: number, base: number, size: number, seed: number, color: string) {
  for (let x = 0; x < width; x += 2) {
    const wave = Math.sin(x / 31 + seed) + Math.sin(x / 13 + seed * 2) / 2 + Math.sin(x / 5 + seed) / 6;
    const y = Math.round(base - size - wave * size * 0.5);
    paint(x, y, 2, base - y, color);
  }
}

/** The flame as rows, wider in the middle and moved by the air. */
function flame(paint: Paint, x: number, y: number, height: number, width: number, color: string, phase: number) {
  for (let row = 0; row < height; row++) {
    const up = row / height;
    const half = Math.round(width * Math.sin(Math.PI * Math.min(1, 0.28 + up * 0.72)) ** 0.8);
    const sway = Math.round(Math.sin(frame / 3 + row / 4 + phase) * up * 3);
    if (half > 0) paint(x - half + sway, y - row, half * 2 + 1, 1, color);
  }
}

function camp(paint: Paint, width: number, height: number, fire: number) {
  const ground = Math.round(height * 0.68);
  const middle = Math.round(width / 2);
  const band = Math.ceil(ground / SKY.length);
  SKY.forEach((color, i) => {
    paint(0, i * band, width, band, color);
    if (i) for (let x = 0; x < width; x += 2) paint(x, i * band - 1, 1, 1, color);
  });
  for (let i = 0; i < width / 3; i++) {
    const x = Math.floor((chance(i, 3) * 100 + chance(i, 17)) * width / 10000);
    const y = Math.floor((chance(i, 29) * ground) / 125);
    if ((i + Math.floor(frame / 9)) % 13) paint(x, y, 1, 1, i % 4 ? '#8f97c9' : '#ffffff');
  }
  const moon = Math.round(width * 0.82);
  for (let dy = -8; dy <= 8; dy++) {
    const half = Math.round(Math.sqrt(74 - dy * dy));
    paint(moon - half, 26 + dy, half * 2 + 1, 1, '#f3ecd2');
  }
  paint(moon - 5, 22, 4, 3, '#d8cfae');
  paint(moon + 2, 28, 3, 3, '#d8cfae');
  ridge(paint, width, ground, 26, 1, '#1b1d3a');
  ridge(paint, width, ground, 13, 4, '#14162c');
  for (let i = 0; i < width / 13; i++) {
    const x = i * 13 + (chance(i, 7) % 9);
    if (Math.abs(x - middle) > 44) pine(paint, x, ground + 2, 7 + (chance(i, 2) % 7), '#10251f', '#1b3a2d');
  }
  paint(0, ground, width, height - ground, '#141d1a');
  paint(0, ground, width, 1, '#25362c');
  // What the fire lights, in steps.
  const reach = 26 + fire * 44 + (still ? 0 : [0, 1, 2, 1][Math.floor(frame / 3) % 4] ?? 0);
  for (const [part, color] of [[1, '#22291c'], [0.72, '#3a3320'], [0.42, '#5e4423']] as const) {
    const across = Math.round(reach * part);
    const deep = Math.max(2, Math.round(across / 5));
    for (let dy = -deep; dy <= deep; dy++) {
      const half = Math.round(across * Math.sqrt(1 - (dy / (deep + 1)) ** 2));
      if (ground + 9 + dy >= ground) paint(middle - half, ground + 9 + dy, half * 2, 1, color);
    }
  }
  // A tent, with light inside once the fire is alive.
  const tent = middle - 58;
  for (let row = 0; row < 20; row++) {
    paint(tent - row, ground - 14 + row, row * 2 + 1, 1, '#a8431a');
    paint(tent, ground - 14 + row, row + 1, 1, '#d95a1c');
    if (row > 6) paint(tent - ((row - 6) >> 1), ground - 14 + row, row - 5, 1, fire > 0.45 ? '#ffc65c' : '#2a1410');
  }
  // A chest and a log to sit on.
  const chest = middle + 48;
  paint(chest, ground - 4, 18, 13, '#6b4326');
  paint(chest, ground - 4, 18, 5, '#8a5a34');
  paint(chest, ground + 1, 18, 1, '#2f1c10');
  paint(chest + 8, ground, 3, 3, '#c9ccd4');
  paint(middle + 22, ground + 9, 18, 5, '#5b3d25');
  paint(middle + 22, ground + 9, 18, 1, '#7d5735');
  paint(middle + 22, ground + 9, 4, 5, '#a37a4d');

  const y = ground + 10;
  for (let i = 0; i < 7; i++) paint(middle - 15 + i * 5, y + (i % 2), 4, 3, i % 2 ? '#565b69' : '#6f7585');
  paint(middle - 11, y - 3, 22, 3, '#5b3d25');
  paint(middle - 8, y - 5, 16, 2, '#7d5735');
  const tall = Math.round(9 + fire * 27) + (still ? 0 : chance(Math.floor(frame / 2), 5) % 3);
  const wide = 4 + fire * 7;
  flame(paint, middle, y - 4, tall, wide, '#e2430f', 0);
  flame(paint, middle, y - 4, Math.round(tall * 0.76), wide * 0.74, '#ff6b1a', 1);
  flame(paint, middle, y - 4, Math.round(tall * 0.5), wide * 0.5, '#ffb020', 2);
  flame(paint, middle, y - 4, Math.round(tall * 0.26), wide * 0.28, '#fff0b8', 3);
  if (still) return;
  for (let i = 0; i < 5 + fire * 14; i++) {
    const life = (frame + chance(i, 13)) % (26 + (i % 5) * 6);
    const x = middle + Math.round(Math.sin(life / 6 + i) * (3 + life / 5)) + (i % 7) - 3;
    paint(x, y - tall - life * 1.4, 1, 1, life < 14 ? '#ffd36b' : '#c4470a');
  }
}

function draw() {
  const element = root();
  const canvas = element?.querySelector('canvas');
  const context = canvas?.getContext('2d');
  if (!element || !canvas || !context) return;
  const scale = Math.max(3, Math.round(innerHeight / 190));
  const [width, height] = [Math.ceil(innerWidth / scale), Math.ceil(innerHeight / scale)];
  if (canvas.width !== width || canvas.height !== height) {
    canvas.width = width;
    canvas.height = height;
    canvas.style.width = `${width * scale}px`;
    canvas.style.height = `${height * scale}px`;
  }
  const paint: Paint = (x, y, w, h, color) => {
    context.fillStyle = color;
    context.fillRect(Math.round(x), Math.round(y), w, h);
  };
  camp(paint, width, height, shown / 100);
  const bar = element.querySelector<HTMLElement>('.bar');
  if (!bar) return;
  // In blocks, as everything else here.
  const blocks = (value: number) => `${Math.round(value / 2.5) * 2.5}%`;
  (bar.firstElementChild as HTMLElement).style.width = blocks(shown);
  element.setAttribute('aria-valuenow', String(Math.round(shown)));
  const text = steps.filter(([from]) => from <= shown).at(-1)?.[1] ?? '';
  if (text) element.setAttribute('aria-valuetext', text);
  const line = `${text ? `${text} ` : ''}${Math.round(shown)}%`;
  const x = Math.round((width - pixelWidth(line)) / 2);
  const y = Math.round(bar.getBoundingClientRect().top / scale) - 14;
  pixelText(paint, line, x, y + 1, '#000000');
  pixelText(paint, line, x, y, '#ffffff');
}

function tick() {
  frame += 1;
  // Never faster than the shortest time, never ahead of what is done.
  const allowed = still ? 100 : ((performance.now() - began) / SHORTEST) * 100;
  shown = Math.min(goal, allowed, still ? 100 : shown + 6);
  draw();
}

export function startLoading(): void {
  began = performance.now();
  if (still) shown = goal;
  draw();
  addEventListener('resize', draw);
  timer = setInterval(tick, TICK);
}

/** How much is done, what comes next and whether nothing should move. */
export function loadingAt(percent: number, next = '', calm = still): void {
  // Its text belongs to what goes from the last goal to this one.
  if (next) steps.push([percent === 100 ? 100 : steps.length ? goal : 0, next]);
  goal = Math.max(goal, percent);
  still = calm;
}

function leave() {
  clearInterval(timer);
  removeEventListener('resize', draw);
  root()?.remove();
}

export async function finishLoading(last: string, calm: boolean): Promise<void> {
  loadingAt(100, last, calm);
  await new Promise<void>((resolve) => {
    const wait = setInterval(() => {
      if (shown < 100) return;
      clearInterval(wait);
      resolve();
    }, TICK);
  });
  if (calm) return leave();
  root()?.setAttribute('data-leaving', '');
  setTimeout(leave, 320);
}

/** Without the application there is no language to say it in. */
export function failLoading(error: unknown): void {
  clearInterval(timer);
  steps.push([0, error instanceof Error ? error.message : String(error)]);
  draw();
}
