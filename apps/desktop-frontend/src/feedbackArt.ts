import type { FeedbackKind } from './api';
import type { Paint } from './pixelScenes';

/** What each kind of comment looks like. Drawn by code. */
export const ART_WIDTH = 96;
export const ART_HEIGHT = 72;

const GROUNDS: Record<FeedbackKind, readonly [string, string]> = {
  bug: ['#4a1420', '#64202f'],
  idea: ['#2b2140', '#1f1730'],
  other: ['#17305a', '#102344'],
};

/** A tile of floor seen from a corner, for things to stand on. */
function floor(paint: Paint, color: string) {
  for (let i = 0; i < 20; i++) {
    const half = i < 10 ? (i + 1) * 4 : (20 - i) * 4;
    paint(48 - half, 46 + i, half * 2, 1, color);
  }
}

function bug(paint: Paint, frame: number) {
  // A screen with a crack, and who did it walking away.
  paint(28, 12, 42, 32, '#1b1016');
  paint(27, 11, 42, 32, '#e9dcc8');
  paint(30, 14, 36, 24, '#241019');
  const blink = frame % 14 < 11;
  paint(33, 17, 12, 2, '#7a3340');
  paint(33, 21, 18, 2, '#54222d');
  paint(33, 25, 9, 2, '#54222d');
  if (blink) {
    paint(35, 30, 7, 5, '#e5484d');
    paint(38, 31, 1, 2, '#ffffff');
    paint(38, 34, 1, 1, '#ffffff');
  }
  for (const [x, y] of [[62, 14], [61, 15], [59, 16], [58, 17], [59, 18], [57, 19], [55, 20], [56, 21], [54, 22], [58, 20], [60, 21], [62, 22], [55, 24], [57, 25]] as const) paint(x, y, 1, 1, '#ff9d94');
  paint(44, 43, 8, 5, '#c9b89f');
  paint(38, 48, 20, 3, '#e9dcc8');
  paint(38, 51, 20, 1, '#a8977f');
  const x = 24 + (frame % 96) / 2;
  const step = frame % 4 < 2 ? 0 : 1;
  for (const leg of [1, 5, 9]) {
    paint(x + leg - step, 62, 1, 2, '#120a0d');
    paint(x + leg + step, 55, 1, 2, '#120a0d');
  }
  paint(x, 57, 11, 5, '#e5484d');
  paint(x + 1, 56, 9, 1, '#ff7a72');
  paint(x + 5, 56, 1, 6, '#120a0d');
  for (const [dx, dy] of [[2, 1], [8, 1], [3, 3], [7, 3]] as const) paint(x + dx, 57 + dy, 1, 1, '#120a0d');
  paint(x + 11, 57, 3, 4, '#120a0d');
  paint(x + 13, 55, 1, 2, '#120a0d');
}

function idea(paint: Paint, frame: number) {
  const on = frame % 40 > 3 && frame % 40 !== 6;
  const glass = on ? '#ffc94d' : '#6f6386';
  const light = on ? '#fff0b8' : '#8f83a6';
  const rows = [8, 14, 18, 22, 24, 26, 26, 26, 26, 24, 22, 20, 16, 14, 10, 10, 10];
  rows.forEach((wide, i) => {
    paint(48 - wide / 2, 14 + i * 2, wide, 2, glass);
    if (i > 1 && i < 9) paint(48 - wide / 2 + 2, 14 + i * 2, 3, 2, light);
  });
  const wire = on ? '#ff6b1a' : '#3b3150';
  paint(43, 30, 2, 2, wire);
  paint(47, 28, 2, 2, wire);
  paint(51, 30, 2, 2, wire);
  paint(45, 32, 2, 12, wire);
  paint(49, 32, 2, 12, wire);
  paint(43, 48, 10, 2, '#d8dce6');
  paint(43, 51, 10, 2, '#a4abbd');
  paint(43, 54, 10, 2, '#d8dce6');
  paint(45, 57, 6, 2, '#6d7488');
  if (!on) return;
  const far = frame % 12 < 6 ? 0 : 1;
  for (const side of [-1, 1]) {
    paint(side < 0 ? 23 - far : 68 + far, 28, 5, 2, '#f5b52e');
    for (let i = 0; i < 4; i++) paint(48 + side * (18 + i + far) - 1, 13 - i - far, 2, 1, '#f5b52e');
  }
  paint(47, 4 - far, 2, 5, '#f5b52e');
}

function other(paint: Paint, frame: number) {
  const bubble = (x: number, y: number, wide: number, high: number, color: string, shade: string, tail: number) => {
    paint(x + 2, y, wide - 4, high, color);
    paint(x, y + 2, wide, high - 4, color);
    paint(x + 2, y + high - 2, wide - 4, 2, shade);
    paint(tail, y + high, 6, 2, shade);
    paint(tail + 2, y + high + 2, 3, 2, shade);
  };
  const lift = frame % 24 < 12 ? 0 : 1;
  bubble(48, 12 + lift, 32, 22, '#7db4e6', '#4a83bd', 68);
  paint(54, 18 + lift, 20, 2, '#17305a');
  paint(54, 23 + lift, 14, 2, '#17305a');
  bubble(16, 26 - lift, 38, 24, '#fff6ea', '#d9c7ae', 22);
  for (let i = 0; i < 3; i++) {
    const up = Math.floor(frame / 3) % 6 === i ? 2 : 0;
    paint(24 + i * 9, 36 - lift - up, 4, 4, '#ff6b1a');
  }
}

const SCENES = { bug, idea, other };

export function drawFeedback(context: CanvasRenderingContext2D, kind: FeedbackKind, frame: number): void {
  const paint: Paint = (x, y, w, h, color) => {
    context.fillStyle = color;
    context.fillRect(Math.round(x), Math.round(y), w, h);
  };
  const [back, ground] = GROUNDS[kind];
  paint(0, 0, ART_WIDTH, ART_HEIGHT, back);
  floor(paint, ground);
  SCENES[kind](paint, frame);
}
