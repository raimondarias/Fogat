/**
 * The pixel art of the website, drawn with the code of the app.
 * `npm run build:site` turns this into `site/assets/scenes.js`.
 */
import { drawScene, SCENE_HEIGHT, SCENE_WIDTH, type Paint, type Scene } from '../../apps/desktop-frontend/src/pixelScenes';

const calm = matchMedia('(prefers-reduced-motion: reduce)');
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

interface Camp {
  width: number;
  height: number;
  /** Where the fire is, and the row the ground starts at. */
  middle: number;
  ground: number;
  /** From 0, some embers, to 1. */
  fire: number;
  /** The moon only fits over a tall sky. */
  moon: boolean;
  /** No stars behind the words: left, top, right and bottom. */
  words: [number, number, number, number];
}

/** The camp of the app's loading screen, with its fire wherever the page needs it. */
function still({ width, height, middle, ground, moon }: Camp, paint: Paint) {
  const band = Math.ceil(ground / SKY.length);
  SKY.forEach((color, i) => {
    paint(0, i * band, width, band, color);
    if (i) for (let x = 0; x < width; x += 2) paint(x, i * band - 1, 1, 1, color);
  });
  if (moon) {
    const at = Math.round(width * 0.9);
    for (let dy = -8; dy <= 8; dy++) {
      const half = Math.round(Math.sqrt(74 - dy * dy));
      paint(at - half, 38 + dy, half * 2 + 1, 1, '#f3ecd2');
    }
    paint(at - 5, 34, 4, 3, '#d8cfae');
    paint(at + 2, 40, 3, 3, '#d8cfae');
  }
  ridge(paint, width, ground, 26, 1, '#1b1d3a');
  ridge(paint, width, ground, 13, 4, '#14162c');
  for (let i = 0; i < width / 13; i++) {
    const x = i * 13 + (chance(i, 7) % 9);
    if (Math.abs(x - middle) > 44) pine(paint, x, ground + 2, 7 + (chance(i, 2) % 7), '#10251f', '#1b3a2d');
  }
  paint(0, ground, width, height - ground, '#141d1a');
  paint(0, ground, width, 1, '#25362c');
}

function stars({ width, ground, words: [left, top, right, bottom] }: Camp, frame: number, paint: Paint) {
  for (let i = 0; i < width / 3; i++) {
    const x = Math.floor(((chance(i, 3) * 100 + chance(i, 17)) * width) / 10000);
    const y = Math.floor((chance(i, 29) * ground) / 170);
    if (x > left && x < right && y > top && y < bottom) continue;
    if ((i + Math.floor(frame / 9)) % 13) paint(x, y, 1, 1, i % 4 ? '#8f97c9' : '#ffffff');
  }
}

function flame(paint: Paint, x: number, y: number, height: number, width: number, color: string, phase: number, frame: number) {
  for (let row = 0; row < height; row++) {
    const up = row / height;
    const half = Math.round(width * Math.sin(Math.PI * Math.min(1, 0.28 + up * 0.72)) ** 0.8);
    const sway = Math.round(Math.sin(frame / 3 + row / 4 + phase) * up * 3);
    if (half > 0) paint(x - half + sway, y - row, half * 2 + 1, 1, color);
  }
}

function alive({ middle, ground, fire }: Camp, frame: number, moving: boolean, paint: Paint) {
  // What the fire lights, in steps.
  const reach = 26 + fire * 44 + (moving ? ([0, 1, 2, 1][Math.floor(frame / 3) % 4] ?? 0) : 0);
  for (const [part, color] of [[1, '#22291c'], [0.72, '#3a3320'], [0.42, '#5e4423']] as const) {
    const across = Math.round(reach * part);
    const deep = Math.max(2, Math.round(across / 5));
    for (let dy = -deep; dy <= deep; dy++) {
      const half = Math.round(across * Math.sqrt(1 - (dy / (deep + 1)) ** 2));
      if (dy >= -9) paint(middle - half, ground + 9 + dy, half * 2, 1, color);
    }
  }
  const tent = middle - 58;
  for (let row = 0; row < 20; row++) {
    paint(tent - row, ground - 14 + row, row * 2 + 1, 1, '#a8431a');
    paint(tent, ground - 14 + row, row + 1, 1, '#d95a1c');
    if (row > 6) paint(tent - ((row - 6) >> 1), ground - 14 + row, row - 5, 1, fire > 0.45 ? '#ffc65c' : '#2a1410');
  }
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
  const tall = Math.round(9 + fire * 27) + (moving ? chance(Math.floor(frame / 2), 5) % 3 : 0);
  const wide = 4 + fire * 7;
  flame(paint, middle, y - 4, tall, wide, '#e2430f', 0, frame);
  flame(paint, middle, y - 4, Math.round(tall * 0.76), wide * 0.74, '#ff6b1a', 1, frame);
  flame(paint, middle, y - 4, Math.round(tall * 0.5), wide * 0.5, '#ffb020', 2, frame);
  flame(paint, middle, y - 4, Math.round(tall * 0.26), wide * 0.28, '#fff0b8', 3, frame);
  if (!moving) return;
  for (let i = 0; i < 5 + fire * 14; i++) {
    const life = (frame + chance(i, 13)) % (26 + (i % 5) * 6);
    const x = middle + Math.round(Math.sin(life / 6 + i) * (3 + life / 5)) + (i % 7) - 3;
    paint(x, y - tall - life * 1.4, 1, 1, life < 14 ? '#ffd36b' : '#c4470a');
  }
}

const painter =
  (context: CanvasRenderingContext2D): Paint =>
  (x, y, w, h, color) => {
    context.fillStyle = color;
    context.fillRect(Math.round(x), Math.round(y), w, h);
  };

/** Calls `draw` with the frame while the canvas is on screen and things may move. */
function play(canvas: HTMLElement, every: number, draw: (frame: number, moving: boolean) => void) {
  let frame = 0;
  let timer: ReturnType<typeof setInterval> | undefined;
  let seen = false;
  const update = () => {
    clearInterval(timer);
    draw(frame, !calm.matches);
    if (seen && !calm.matches && !document.hidden) timer = setInterval(() => draw(++frame, true), every);
  };
  new IntersectionObserver(([entry]) => {
    seen = entry?.isIntersecting ?? false;
    update();
  }).observe(canvas);
  calm.addEventListener('change', update);
  document.addEventListener('visibilitychange', update);
  return update;
}

function camp(canvas: HTMLCanvasElement) {
  const context = canvas.getContext('2d');
  const holder = canvas.parentElement;
  if (!context || !holder) return;
  const paint = painter(context);
  // What never changes is painted once.
  const back = document.createElement('canvas');
  const backContext = back.getContext('2d');
  if (!backContext) return;
  let scene: Camp;
  const measure = () => {
    const { clientWidth, clientHeight } = holder;
    const narrow = clientWidth < 900;
    const scale = narrow ? 3 : 4;
    const [width, height] = [Math.ceil(clientWidth / scale), Math.ceil(clientHeight / scale)];
    // `data-ground` is how many CSS pixels of ground there are under the horizon.
    const under = parseFloat(getComputedStyle(canvas).getPropertyValue('--ground')) || 120;
    const from = holder.getBoundingClientRect();
    const boxes = [...(holder.nextElementSibling?.querySelectorAll('h1, h2, p') ?? [])].map((one) => one.getBoundingClientRect());
    const edge = (value: number, start: number) => Math.round((value - start) / scale);
    scene = {
      words: [
        edge(Math.min(...boxes.map((b) => b.left)), from.left) - 3,
        edge(Math.min(...boxes.map((b) => b.top)), from.top) - 3,
        edge(Math.max(...boxes.map((b) => b.right)), from.left) + 3,
        edge(Math.max(...boxes.map((b) => b.bottom)), from.top) + 3,
      ],
      width,
      height,
      middle: Math.round(width * (narrow || canvas.dataset.camp === 'middle' ? 0.5 : 0.73)),
      ground: height - Math.round(under / scale),
      fire: Number(canvas.dataset.fire ?? 1),
      moon: canvas.dataset.camp !== 'middle' && !narrow,
    };
    for (const one of [canvas, back]) [one.width, one.height] = [width, height];
    canvas.style.width = `${width * scale}px`;
    canvas.style.height = `${height * scale}px`;
    still(scene, painter(backContext));
  };
  measure();
  const update = play(canvas, 70, (frame, moving) => {
    context.drawImage(back, 0, 0);
    stars(scene, frame, paint);
    alive(scene, frame, moving, paint);
  });
  new ResizeObserver(() => {
    measure();
    update();
  }).observe(holder);
}

function banner(canvas: HTMLCanvasElement) {
  const context = canvas.getContext('2d');
  if (!context) return;
  [canvas.width, canvas.height] = [SCENE_WIDTH, SCENE_HEIGHT];
  play(canvas, 180, (frame) => drawScene(context, canvas.dataset.scene as Scene, frame));
}

document.querySelectorAll<HTMLCanvasElement>('canvas[data-camp]').forEach(camp);
document.querySelectorAll<HTMLCanvasElement>('canvas[data-scene]').forEach(banner);
