/**
 * Reads the colours a server gives its console: terminal codes and Minecraft's
 * own `§` ones. No imports, so its test runs without a browser.
 */
type Rgb = [number, number, number];

export interface Span {
  text: string;
  colour?: Rgb;
  back?: Rgb;
  bold?: boolean;
  dim?: boolean;
  italic?: boolean;
  underline?: boolean;
  strike?: boolean;
}

const hex = (value: string): Rgb => [0, 2, 4].map((at) => parseInt(value.slice(at, at + 2), 16)) as Rgb;

/** The 16 of a terminal, in tones that go with Fogat's. */
const BASIC = (
  '3b4048 f2566a 3ecf6e e8b84a 5ea8ff c58cff 4fd0d9 d5d8de ' +
  '7d8590 ff8a97 6fe394 ffd166 8cc1ff dbb2ff 86e6ec ffffff'
).split(' ').map(hex);
/** Minecraft's, from §0 to §f. */
const GAME = (
  '000000 0000aa 00aa00 00aaaa aa0000 aa00aa ffaa00 aaaaaa ' +
  '555555 5555ff 55ff55 55ffff ff5555 ff55ff ffff55 ffffff'
).split(' ').map(hex);

function indexed(value: number): Rgb | undefined {
  if (value < 16) return BASIC[value];
  if (value > 255) return undefined;
  if (value > 231) return [8 + (value - 232) * 10, 8 + (value - 232) * 10, 8 + (value - 232) * 10];
  const step = (part: number) => (part ? 55 + part * 40 : 0);
  const cube = value - 16;
  return [step(Math.floor(cube / 36)), step(Math.floor(cube / 6) % 6), step(cube % 6)];
}

type Style = Omit<Span, 'text'>;

function apply(style: Style, codes: string): Style {
  let next = { ...style };
  const values = codes.split(';').map(Number);
  for (let at = 0; at < values.length; at++) {
    const code = values[at] ?? 0;
    if (code === 0) next = {};
    else if (code === 1) next.bold = true;
    else if (code === 2) next.dim = true;
    else if (code === 3) next.italic = true;
    else if (code === 4) next.underline = true;
    else if (code === 9) next.strike = true;
    else if (code === 22) next.bold = next.dim = undefined;
    else if (code === 23) next.italic = undefined;
    else if (code === 24) next.underline = undefined;
    else if (code === 29) next.strike = undefined;
    else if (code >= 30 && code <= 37) next.colour = BASIC[code - 30];
    else if (code >= 90 && code <= 97) next.colour = BASIC[code - 82];
    else if (code === 39) next.colour = undefined;
    else if (code >= 40 && code <= 47) next.back = BASIC[code - 40];
    else if (code >= 100 && code <= 107) next.back = BASIC[code - 92];
    else if (code === 49) next.back = undefined;
    else if (code === 38 || code === 48) {
      let colour: Rgb | undefined;
      if (values[at + 1] === 5) {
        colour = indexed(values[at + 2] ?? 256);
        at += 2;
      } else if (values[at + 1] === 2) {
        const rgb = values.slice(at + 2, at + 5);
        if (rgb.length === 3 && rgb.every((part) => part <= 255)) colour = rgb as Rgb;
        at += 4;
      }
      if (code === 38) next.colour = colour;
      else next.back = colour;
    }
  }
  return next;
}

function applyGame(style: Style, code: string): Style {
  const name = code.toLowerCase();
  // A colour also ends bold and the rest, as in the game.
  if (name.length > 1) return { colour: hex(name.replace(/§/g, '').slice(1)) };
  const index = '0123456789abcdef'.indexOf(name);
  if (index >= 0) return { colour: GAME[index] };
  if (name === 'l') return { ...style, bold: true };
  if (name === 'm') return { ...style, strike: true };
  if (name === 'n') return { ...style, underline: true };
  if (name === 'o') return { ...style, italic: true };
  return name === 'r' ? {} : style;
}

/** A code of the terminal, a `§x§r§r§g§g§b§b` colour, or any other `§` one. */
// eslint-disable-next-line no-control-regex
const CODE = /\u001b\[([0-9;]*)([@-~])|§(x(?:§[0-9a-f]){6}|[0-9a-fk-orx])/gi;

/** The text in pieces of the same look. Together they are the text without codes. */
export function readSpans(input: string): Span[] {
  if (!input.includes('\u001b') && !input.includes('§')) return [{ text: input }];
  const spans: Span[] = [];
  let style: Style = {};
  let from = 0;
  const push = (to: number) => {
    if (to > from) spans.push({ ...style, text: input.slice(from, to) });
  };
  for (const found of input.matchAll(CODE)) {
    push(found.index);
    from = found.index + found[0].length;
    if (found[3]) style = applyGame(style, found[3]);
    else if (found[2] === 'm') style = apply(style, found[1] ?? '');
  }
  push(input.length);
  return spans;
}

export const plain = (spans: Span[]): string => spans.map((span) => span.text).join('');
export const isStyled = (spans: Span[]): boolean => spans.some((span) => Object.keys(span).some((key) => key !== 'text' && span[key as keyof Span]));

/** The spans between two positions of their text. */
export function cut(spans: Span[], start: number, end = Infinity): Span[] {
  const kept: Span[] = [];
  let at = 0;
  for (const span of spans) {
    const text = span.text.slice(Math.max(0, start - at), Math.max(0, end - at));
    if (text) kept.push({ ...span, text });
    at += span.text.length;
  }
  return kept;
}

/** Splits them so that what is searched can be highlighted, even across colours. */
export function highlight(spans: Span[], query: string): (Span & { hit?: boolean })[] {
  if (!query) return spans;
  const lower = plain(spans).toLowerCase();
  const found: (Span & { hit?: boolean })[] = [];
  let from = 0;
  for (let at = lower.indexOf(query); at >= 0; at = lower.indexOf(query, from)) {
    found.push(...cut(spans, from, at));
    from = at + query.length;
    found.push(...cut(spans, at, from).map((span) => ({ ...span, hit: true })));
  }
  return [...found, ...cut(spans, from)];
}

function light([r, g, b]: Rgb): number {
  const part = (value: number) => (value <= 10 ? value / 3294.6 : ((value / 255 + 0.055) / 1.055) ** 2.4);
  return 0.2126 * part(r) + 0.7152 * part(g) + 0.0722 * part(b);
}
const contrast = (a: Rgb, b: Rgb): number => {
  const [x, y] = [light(a), light(b)];
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
};

/** The same colour, moved only as much as it takes to be read on that background. */
export function readable(colour: Rgb, back: Rgb): Rgb {
  const towards = light(back) > 0.18 ? 0 : 255;
  let result = colour;
  for (let step = 1; step <= 20 && contrast(result, back) < 4.5; step++) {
    result = colour.map((part) => Math.round(part + ((towards - part) * step) / 20)) as Rgb;
  }
  return result;
}

const DARK: Rgb = [15, 17, 20];
const LIGHT: Rgb = [255, 255, 255];
const css = (colour: Rgb) => `rgb(${colour.join(' ')})`;
const known = new Map<string, Record<string, string>>();

/** Its colours for both themes: the stylesheet picks `--on-dark` or `--on-light`. */
export function coloursOf(span: Span): Record<string, string> | undefined {
  if (!span.colour && !span.back) return undefined;
  const key = `${span.colour}/${span.back}`;
  let style = known.get(key);
  if (!style) {
    style = {};
    const { back } = span;
    if (back) style['background-color'] = css(back);
    const ink = span.colour ?? (back && light(back) > 0.18 ? DARK : LIGHT);
    style['--on-dark'] = css(readable(ink, back ?? DARK));
    style['--on-light'] = css(readable(ink, back ?? LIGHT));
    // Gradients bring a new colour for every letter.
    if (known.size > 4000) known.clear();
    known.set(key, style);
  }
  return style;
}

export const looksOf = (span: Span): Record<string, boolean | undefined> => ({
  painted: !!(span.colour || span.back),
  bold: span.bold,
  dim: span.dim,
  italic: span.italic,
  underline: span.underline,
  strike: span.strike,
});
