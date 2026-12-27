import type { Paint } from './pixelScenes';

/** Capital letters for pixel art, 5x7, each row as the bits of a number. */
const LETTERS: Record<string, number[]> = {
  A: [14, 17, 17, 31, 17, 17, 17], B: [30, 17, 17, 30, 17, 17, 30], C: [14, 17, 16, 16, 16, 17, 14],
  D: [30, 17, 17, 17, 17, 17, 30], E: [31, 16, 16, 30, 16, 16, 31], F: [31, 16, 16, 30, 16, 16, 16],
  G: [14, 17, 16, 23, 17, 17, 14], H: [17, 17, 17, 31, 17, 17, 17], I: [14, 4, 4, 4, 4, 4, 14],
  J: [1, 1, 1, 1, 1, 17, 14], K: [17, 18, 20, 24, 20, 18, 17], L: [16, 16, 16, 16, 16, 16, 31],
  M: [17, 27, 21, 21, 17, 17, 17], N: [17, 25, 21, 19, 17, 17, 17], O: [14, 17, 17, 17, 17, 17, 14],
  P: [30, 17, 17, 30, 16, 16, 16], Q: [14, 17, 17, 17, 21, 18, 13], R: [30, 17, 17, 30, 20, 18, 17],
  S: [15, 16, 16, 14, 1, 1, 30], T: [31, 4, 4, 4, 4, 4, 4], U: [17, 17, 17, 17, 17, 17, 14],
  V: [17, 17, 17, 17, 17, 10, 4], W: [17, 17, 17, 21, 21, 27, 17], X: [17, 17, 10, 4, 10, 17, 17],
  Y: [17, 17, 10, 4, 4, 4, 4], Z: [31, 1, 2, 4, 8, 16, 31],
  0: [14, 17, 19, 21, 25, 17, 14], 1: [4, 12, 4, 4, 4, 4, 14], 2: [14, 17, 1, 6, 8, 16, 31],
  3: [14, 17, 1, 6, 1, 17, 14], 4: [2, 6, 10, 18, 31, 2, 2], 5: [31, 16, 30, 1, 1, 17, 14],
  6: [14, 16, 16, 30, 17, 17, 14], 7: [31, 1, 2, 4, 4, 4, 4], 8: [14, 17, 17, 14, 17, 17, 14],
  9: [14, 17, 17, 15, 1, 1, 14], '-': [0, 0, 0, 14, 0, 0, 0], '%': [17, 1, 2, 4, 8, 16, 17],
};
/** Narrow signs: their width and rows. */
const SIGNS: Record<string, [number, number[]]> = {
  ' ': [2, []],
  '.': [1, [0, 0, 0, 0, 0, 0, 1]],
  ',': [2, [0, 0, 0, 0, 0, 1, 1, 2]],
  '!': [1, [1, 1, 1, 1, 1, 0, 1]],
  '¡': [1, [1, 0, 1, 1, 1, 1, 1]],
  "'": [1, [1, 1]],
  '…': [5, [0, 0, 0, 0, 0, 0, 21]],
};
/** Marks over or under a letter: first row and rows. */
const MARKS: Record<string, [number, number[]]> = {
  '\u0301': [-3, [2, 4]],
  '\u0300': [-3, [8, 4]],
  '\u0302': [-3, [4, 10]],
  '\u0303': [-3, [13, 22]],
  '\u0308': [-2, [10]],
  '\u0327': [7, [4, 8]],
};

const signs = (text: string) => [...text.toUpperCase().replaceAll('’', "'").normalize('NFD')];
const widthOf = (sign: string) => SIGNS[sign]?.[0] ?? 5;

/** Whether it has every letter of a text: it knows no Greek, Cyrillic, Arabic or Asian ones. */
export const canDraw = (text: string): boolean => signs(text).every((sign) => sign in LETTERS || sign in SIGNS || sign in MARKS);

export function pixelWidth(text: string): number {
  return signs(text).reduce((sum, sign) => sum + (sign in MARKS ? 0 : widthOf(sign) + 1), -1);
}

export function pixelText(paint: Paint, text: string, x: number, y: number, color: string): void {
  let last = x;
  const rows = (list: number[], width: number, left: number, top: number) =>
    list.forEach((bits, dy) => {
      for (let dx = 0; dx < width; dx++) if (bits & (1 << (width - 1 - dx))) paint(left + dx, top + dy, 1, 1, color);
    });
  for (const sign of signs(text)) {
    const mark = MARKS[sign];
    if (mark) {
      rows(mark[1], 5, last, y + mark[0]);
      continue;
    }
    const [width, list] = SIGNS[sign] ?? [5, LETTERS[sign] ?? []];
    rows(list, width, x, y);
    last = x;
    x += width + 1;
  }
}
