/** Main colors to choose from. All of them read well with dark text on top. */
export const ACCENTS = {
  fogat: { brand: '#ff6b1a', spark: '#ffb020' },
  red: { brand: '#f87171', spark: '#fdba74' },
  coral: { brand: '#fb7185', spark: '#fda4af' },
  pink: { brand: '#f472b6', spark: '#f9a8d4' },
  violet: { brand: '#a78bfa', spark: '#d8b4fe' },
  indigo: { brand: '#818cf8', spark: '#a5b4fc' },
  blue: { brand: '#528bff', spark: '#7dd3fc' },
  sky: { brand: '#38bdf8', spark: '#a5f3fc' },
  teal: { brand: '#14b8a6', spark: '#5eead4' },
  green: { brand: '#22c55e', spark: '#86efac' },
  lime: { brand: '#84cc16', spark: '#d9f99d' },
  amber: { brand: '#f59e0b', spark: '#fcd34d' },
} as const;
export type Accent = keyof typeof ACCENTS;
export const ACCENT_NAMES = Object.keys(ACCENTS) as Accent[];
export const DEFAULT_ACCENT: Accent = 'fogat';

const DARK = '#15171b';
const WHITE = '#ffffff';

const channels = (hex: string) => [1, 3, 5].map((at) => parseInt(hex.slice(at, at + 2), 16));

/** `amount` of `other` over `hex`, from 0 to 1. */
export function mix(hex: string, other: string, amount: number): string {
  const top = channels(other);
  return `#${channels(hex)
    .map((value, index) => Math.round(value + ((top[index] ?? 0) - value) * amount))
    .map((value) => value.toString(16).padStart(2, '0'))
    .join('')}`;
}

function luminance(hex: string): number {
  const [r = 0, g = 0, b = 0] = channels(hex).map((value) => {
    const part = value / 255;
    return part <= 0.04045 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

export function contrast(a: string, b: string): number {
  const [high = 0, low = 0] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (high + 0.05) / (low + 0.05);
}

export interface Palette {
  brand: string;
  spark: string;
  /** Text over `brand`. */
  text: string;
}

/** Colors for a saved accent. One of the person's own is moved only as much as
 * needed to be told apart from the background. */
export function paletteOf(accent: string, light: boolean): Palette {
  const known = ACCENTS[accent as Accent] as { brand: string; spark: string } | undefined;
  let { brand, spark } = known ?? ACCENTS[DEFAULT_ACCENT];
  if (!known && /^#[0-9a-f]{6}$/i.test(accent)) {
    const [background, towards, enough] = light ? [WHITE, '#000000', 1.8] : ['#27292e', WHITE, 3];
    brand = accent.toLowerCase();
    for (let step = 1; step <= 10 && contrast(brand, background) < enough; step++) {
      brand = mix(accent, towards, step / 10);
    }
    spark = mix(brand, WHITE, 0.45);
  }
  return { brand, spark, text: contrast(brand, DARK) >= contrast(brand, WHITE) ? DARK : WHITE };
}
