import { cloud, fire, SOUL_FIRE, type Paint } from './pixelScenes';

/** Original pixel art of the installation: a house that builds itself. */
const BLOCK = 7;
const HOUSE = [
  '...rrr...',
  '..rrrrr..',
  '.rrrrrrr.',
  'rrrrrrrrr',
  '.lwwwwwl.',
  '.lgwwwgl.',
  '.lwwdwwl.',
  '.lwwdwwl.',
];
const STEP = 4;
const REST = 36;

const SKIES: Record<string, { sky: string[]; hill: string; ground: string; roof: string; dark?: boolean }> = {
  Vanilla: { sky: ['#3f8fd0', '#5aa9e6', '#7fbfec', '#a6d5f4'], hill: '#5f9f52', ground: '#6fae58', roof: '#a5482f' },
  Bedrock: { sky: ['#14161c', '#1c2029', '#262c38', '#333b4a'], hill: '#2b303b', ground: '#3a404d', roof: '#3fa7a0', dark: true },
  Endstone: { sky: ['#130f22', '#1a152e', '#221b3b', '#2b2249'], hill: '#c6c184', ground: '#e5e2a8', roof: '#ff6b1a', dark: true },
  Altay: { sky: ['#568fca', '#78a9da', '#9dc4e8', '#c3ddf2'], hill: '#6f7f9c', ground: '#58a04c', roof: '#5b6a86' },
  Chorus: { sky: ['#1e1436', '#2a1c4a', '#38265f', '#483176'], hill: '#7d4aa0', ground: '#d9d596', roof: '#c58be8', dark: true },
  Soulshale: { sky: ['#0b1417', '#12242a', '#1a3438', '#244547'], hill: '#2b3242', ground: '#3a4256', roof: '#2fa39c', dark: true },
  Horizon: { sky: ['#1c2a52', '#4a4a86', '#b8647a', '#f2a15c'], hill: '#2a3f66', ground: '#2f6a6a', roof: '#ff6b1a', dark: true },
  Paper: { sky: ['#2a62a5', '#3c7bc0', '#5e9cdb', '#8dbdeb'], hill: '#3f7f6c', ground: '#4f9674', roof: '#d2453d' },
  Purpur: { sky: ['#1b1035', '#2a1850', '#3d226e', '#57308f'], hill: '#4b2880', ground: '#6c3da3', roof: '#a86bd6', dark: true },
  Leaf: { sky: ['#2e7f72', '#3e9684', '#58ab96', '#7cc0a6'], hill: '#3a7d55', ground: '#4a8f62', roof: '#ff6b1a' },
  Arclight: { sky: ['#1a1433', '#2b1d4a', '#442a66', '#6a3e7d'], hill: '#3d2b52', ground: '#2b2144', roof: '#ffb020', dark: true },
  Spigot: { sky: ['#233648', '#33546f', '#4c7591', '#7ba7bd'], hill: '#2a4a55', ground: '#33414d', roof: '#c98b3f', dark: true },
  Folia: { sky: ['#2a6f97', '#3b8bb8', '#5aaed3', '#87cfe8'], hill: '#3b7a67', ground: '#4e8a62', roof: '#ff6b1a' },
  Sponge: { sky: ['#0f3b4a', '#14566a', '#1d7489', '#2a94a6'], hill: '#1a5a66', ground: '#0c2630', roof: '#e8c34a', dark: true },
  Fabric: { sky: ['#8c7653', '#a48b64', '#bda37a', '#d6bf98'], hill: '#80694a', ground: '#8f7a4e', roof: '#5e8a7a' },
  NeoForge: { sky: ['#3a1d2b', '#6a2c2f', '#a04630', '#d2692f'], hill: '#5e2a25', ground: '#7a3a2a', roof: '#f2953c', dark: true },
  Forge: { sky: ['#141a26', '#1b2433', '#25324a', '#33476a'], hill: '#26324a', ground: '#33415c', roof: '#ff6b1a', dark: true },
  Quilt: { sky: ['#312a6b', '#4a3f98', '#6a55b8', '#9a78d4'], hill: '#3f3a86', ground: '#2f8f86', roof: '#f15bb5', dark: true },
};

const blocks = HOUSE.flatMap((row, y) => [...row].map((type, x) => ({ type, x, y })))
  .filter((block) => block.type !== '.')
  .sort((a, b) => b.y - a.y || a.x - b.x);

function block(paint: Paint, type: string, x: number, y: number, roof: string, lit: boolean) {
  const [base, light, shade] = {
    r: [roof, '#ffffff33', '#00000033'],
    l: ['#5b3d25', '#ffffff1f', '#00000033'],
    w: ['#b98a56', '#ffffff2e', '#00000024'],
    g: [lit ? '#ffd98a' : '#9fc6dc', '#ffffff66', '#00000024'],
    d: ['#6b4326', '#ffffff1f', '#00000040'],
  }[type] ?? ['#888888', '#ffffff22', '#00000022'];
  paint(x, y, BLOCK, BLOCK, base as string);
  paint(x, y, BLOCK, 1, light as string);
  paint(x, y + BLOCK - 1, BLOCK, 1, shade as string);
  if (type === 'g') paint(x + 3, y, 1, BLOCK, '#5b3d25');
}

/** Without a frame, the finished house: for whoever asked for less motion. */
export function drawInstall(
  context: CanvasRenderingContext2D,
  width: number,
  height: number,
  kind: string,
  frame: number | null,
): void {
  const paint: Paint = (x, y, w, h, color) => {
    context.fillStyle = color;
    context.fillRect(Math.round(x), Math.round(y), w, h);
  };
  const look = SKIES[kind] ?? (SKIES.Vanilla as (typeof SKIES)[string]);
  const time = frame ?? 0;
  const ground = Math.round(height * 0.68);
  const band = Math.ceil(ground / look.sky.length);
  look.sky.forEach((color, i) => {
    paint(0, i * band, width, band, color);
    const next = look.sky[i + 1];
    if (next) for (let x = i % 2; x < width; x += 2) paint(x, (i + 1) * band - 1, 1, 1, next);
  });
  if (look.dark) {
    for (let i = 0; i < width / 3; i++) {
      const twinkles = (i + Math.floor(time / 6)) % 11 === 0;
      if (!twinkles) paint((i * 53) % width, (i * 29) % Math.round(ground * 0.7), 1, 1, '#e4dcff');
    }
  }
  const around = width + 40;
  for (let i = 0; i < Math.ceil(width / 55); i++) {
    const x = ((i * 61 + time / (6 + (i % 3) * 3)) % around) - 30;
    cloud(paint, x, 8 + ((i * 17) % Math.max(12, ground * 0.35)), look.dark ? '#ffffff22' : '#ffffffcc');
  }
  for (let x = 0; x < width; x += 4) {
    const wave = Math.sin(x / 26) + Math.sin(x / 13 + 2) / 2;
    const y = Math.round((ground - 14 + wave * 6) / 2) * 2;
    paint(x, y, 4, ground - y, look.hill);
  }
  paint(0, ground, width, height - ground, look.ground);
  paint(0, ground, width, 2, '#ffffff26');
  for (let i = 0; i < width / 9; i++) {
    paint((i * 37) % width, ground + 4 + ((i * 23) % Math.max(4, height - ground - 6)), 3, 1, '#00000022');
  }

  const left = Math.round(width / 2 - (9 * BLOCK) / 2);
  const roofTop = ground - HOUSE.length * BLOCK;
  const cycle = blocks.length * STEP + REST;
  const at = frame === null ? cycle - 1 : time % cycle;
  const placed = Math.floor(at / STEP);
  const finished = placed >= blocks.length;
  blocks.slice(0, placed).forEach(({ type, x, y }) => {
    block(paint, type, left + x * BLOCK, roofTop + y * BLOCK, look.roof, finished);
  });
  const falling = blocks[placed];
  if (falling) {
    // Slow at first and faster as it gets close, like anything that falls.
    const height = 26 * (1 - ((at % STEP) / STEP) ** 2);
    block(paint, falling.type, left + falling.x * BLOCK, roofTop + falling.y * BLOCK - height, look.roof, false);
  } else {
    // Smoke from the chimney once somebody lives there.
    paint(left + 6 * BLOCK + 1, roofTop - 3, 5, BLOCK + 3, '#6d6f78');
    for (let i = 0; i < 4; i++) {
      const rise = (time + i * 5) % 20;
      paint(left + 6 * BLOCK + 3 + ((i + Math.floor(rise / 6)) % 3), roofTop - 6 - rise, 2, 2, '#ffffff66');
    }
  }
  fire(paint, left - 30, ground, Math.floor(time / 2), kind === 'Soulshale' ? SOUL_FIRE : undefined);
}
