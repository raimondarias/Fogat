// Draws what the installers show, with the same pixel art as the app.
//
//   node scripts/installer-art.mjs
//
// Its results are in the repository: run it again only after changing a drawing.
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { tmpdir } from 'node:os';
import { deflateSync } from 'node:zlib';
import { buildSync } from 'esbuild';

const root = fileURLToPath(new URL('..', import.meta.url));
const out = join(root, 'apps/desktop/src-tauri/installer');
mkdirSync(out, { recursive: true });

const bundle = join(tmpdir(), `fogat-art-${process.pid}.mjs`);
buildSync({
  stdin: { contents: "export { fire, cloud } from './pixelScenes'; export { pixelText, pixelWidth } from './pixelFont';", resolveDir: join(root, 'apps/desktop-frontend/src'), loader: 'ts' },
  bundle: true, format: 'esm', outfile: bundle, logLevel: 'error',
});
const { fire, pixelText, pixelWidth } = await import(pathToFileURL(bundle));

/** The wordmark, 35x15: flame, spark and letters. */
const LOGO = [
  ['#ff6b1a', 'M9 0h1M8 1h2M6 2h4M2 3h8M1 4h8M0 5h6M0 6h3M0 7h3M0 8h3M0 9h3M0 10h3M0 11h3'],
  ['#ffb020', 'M7 6h1M4 7h4M4 8h4M4 9h3'],
  ['#ffffff', 'M10 5h4M9 6h6M9 7h2M13 7h2M9 8h2M13 8h2M9 9h2M13 9h2M9 10h6M10 11h4M17 5h5M16 6h6M16 7h2M20 7h2M16 8h2M20 8h2M16 9h2M20 9h2M16 10h6M17 11h5M20 12h2M16 13h6M16 14h5M24 5h5M23 6h6M23 7h2M27 7h2M23 8h2M27 8h2M23 9h2M27 9h2M23 10h6M24 11h5M31 3h2M31 4h2M30 5h5M30 6h5M31 7h2M31 8h2M31 9h2M31 10h4M32 11h3'],
];

class Canvas {
  constructor(width, height) {
    Object.assign(this, { width, height, data: new Uint8Array(width * height * 3) });
    this.paint = this.paint.bind(this);
  }
  paint(x, y, w, h, color) {
    const [r, g, b] = [1, 3, 5].map((i) => parseInt(color.slice(i, i + 2), 16));
    const a = color.length > 7 ? parseInt(color.slice(7), 16) / 255 : 1;
    for (let py = Math.max(0, Math.round(y)); py < Math.min(this.height, Math.round(y) + h); py++)
      for (let px = Math.max(0, Math.round(x)); px < Math.min(this.width, Math.round(x) + w); px++) {
        const at = (py * this.width + px) * 3;
        [r, g, b].forEach((v, i) => (this.data[at + i] = Math.round(this.data[at + i] * (1 - a) + v * a)));
      }
  }
  logo(x, y, scale) {
    for (const [color, path] of LOGO)
      for (const [, px, py, w] of path.matchAll(/M(\d+) (\d+)h(\d+)/g)) this.paint(x + px * scale, y + py * scale, w * scale, scale, color);
  }
  scaled(times) {
    const big = new Canvas(this.width * times, this.height * times);
    for (let y = 0; y < big.height; y++)
      for (let x = 0; x < big.width; x++) {
        const from = (Math.floor(y / times) * this.width + Math.floor(x / times)) * 3;
        big.data.set(this.data.subarray(from, from + 3), (y * big.width + x) * 3);
      }
    return big;
  }
  png(file, dpi = 72) {
    const crc = (bytes) => {
      let c = ~0;
      for (const b of bytes) { c ^= b; for (let i = 0; i < 8; i++) c = (c >>> 1) ^ (c & 1 ? 0xedb88320 : 0); }
      return ~c >>> 0;
    };
    const chunk = (name, body) => {
      const inner = Buffer.concat([Buffer.from(name), body]);
      const [size, sum] = [Buffer.alloc(4), Buffer.alloc(4)];
      size.writeUInt32BE(body.length);
      sum.writeUInt32BE(crc(inner));
      return Buffer.concat([size, inner, sum]);
    };
    const head = Buffer.alloc(13);
    head.writeUInt32BE(this.width, 0);
    head.writeUInt32BE(this.height, 4);
    head.set([8, 2, 0, 0, 0], 8);
    const phys = Buffer.alloc(9);
    phys.writeUInt32BE(Math.round(dpi / 0.0254), 0);
    phys.writeUInt32BE(Math.round(dpi / 0.0254), 4);
    phys[8] = 1;
    const rows = Buffer.alloc((this.width * 3 + 1) * this.height);
    for (let y = 0; y < this.height; y++) rows.set(this.data.subarray(y * this.width * 3, (y + 1) * this.width * 3), y * (this.width * 3 + 1) + 1);
    writeFileSync(join(out, file), Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', head), chunk('pHYs', phys), chunk('IDAT', deflateSync(rows, { level: 9 })), chunk('IEND', Buffer.alloc(0))]));
  }
  /** What NSIS takes: 24 bits, from the bottom up. */
  bmp(file) {
    const line = Math.ceil((this.width * 3) / 4) * 4;
    const head = Buffer.alloc(54);
    head.write('BM');
    head.writeUInt32LE(54 + line * this.height, 2);
    head.writeUInt32LE(54, 10);
    head.writeUInt32LE(40, 14);
    head.writeInt32LE(this.width, 18);
    head.writeInt32LE(this.height, 22);
    head.writeUInt16LE(1, 26);
    head.writeUInt16LE(24, 28);
    head.writeUInt32LE(line * this.height, 34);
    const body = Buffer.alloc(line * this.height);
    for (let y = 0; y < this.height; y++)
      for (let x = 0; x < this.width; x++) {
        const at = ((this.height - 1 - y) * this.width + x) * 3;
        body.set([this.data[at + 2], this.data[at + 1], this.data[at]], y * line + x * 3);
      }
    writeFileSync(join(out, file), Buffer.concat([head, body]));
  }
}

/** The same numbers every time. */
function random(seed) {
  let state = seed;
  return () => (state = (state * 1103515245 + 12345) % 2147483648) / 2147483648;
}

function night({ paint, width, height }, colors, stars, until) {
  const band = Math.ceil(height / colors.length);
  colors.forEach((color, i) => {
    paint(0, i * band, width, band, color);
    const next = colors[i + 1];
    if (next) for (let x = i % 2; x < width; x += 2) paint(x, (i + 1) * band - 1, 1, 1, next);
  });
  const dice = random(11);
  for (let i = 0; i < stars; i++) paint(dice() * width, dice() * until, 1, 1, dice() > 0.8 ? '#ffffff' : '#8f9bcf');
}
function moon({ paint }, x, y) {
  paint(x + 1, y, 9, 11, '#f5f1dc');
  paint(x, y + 1, 11, 9, '#f5f1dc');
  paint(x + 2, y + 3, 2, 2, '#d8d2b8');
  paint(x + 6, y + 6, 3, 2, '#d8d2b8');
}
function hills({ paint, width, height }, base, size, phase, top, body) {
  for (let x = 0; x < width; x += 3) {
    const y = Math.round((base + (Math.sin(x / 23 + phase) + Math.sin(x / 11 + phase * 2.3) / 2) * size) / 2) * 2;
    paint(x, y, 3, height - y, body);
    paint(x, y, 3, 2, top);
  }
}
function tree({ paint }, x, y) {
  paint(x + 4, y + 11, 3, 8, '#4a3020');
  paint(x, y + 5, 11, 7, '#1f3d36');
  paint(x + 2, y, 7, 6, '#1f3d36');
  paint(x + 3, y + 1, 2, 3, '#35634f');
  paint(x + 1, y + 6, 3, 2, '#35634f');
}
function house({ paint }, x, y) {
  paint(x + 2, y + 9, 22, 13, '#7a5538');
  for (let i = 0; i < 5; i++) paint(x + i * 2, y + 8 - i * 2, 26 - i * 4, 2, '#8c2f2c');
  paint(x + 5, y + 12, 5, 5, '#ffd98a');
  paint(x + 7, y + 12, 1, 5, '#7a5538');
  paint(x + 16, y + 13, 5, 9, '#3e2a24');
}
const NIGHT = ['#0f1424', '#121930', '#18213d', '#20294a', '#2b3358', '#3a3860', '#4c3f63'];

// macOS: the window of the .dmg, 660x420 points, and more ground below in case
// Finder has its bars hidden or the window grows.
{
  const c = new Canvas(165, 125);
  night(c, NIGHT, 90, 64);
  moon(c, 143, 8);
  hills(c, 68, 6, 0.4, '#2c4354', '#22333f');
  hills(c, 86, 3, 2.2, '#35594a', '#263f38');
  tree(c, 3, 66);
  tree(c, 151, 68);
  c.logo(65, 8, 1);
  // Where each icon stands, and a plate that reads under black and white names.
  for (const x of [42, 123]) {
    c.paint(x - 18, 31, 36, 31, '#0f1424');
    c.paint(x - 19, 32, 38, 29, '#0f1424');
    c.paint(x - 17, 62, 34, 8, '#74819e');
    c.paint(x - 18, 63, 36, 6, '#74819e');
  }
  // From one to the other, in blocks.
  for (let i = 0; i < 5; i++) c.paint(66 + i * 6, 44, 4, 4, i % 2 ? '#ffb020' : '#ff6b1a');
  for (let i = 0; i < 4; i++) for (const side of [-1, 1]) c.paint(96 - i * 3, 44 + side * i * 3, 4, 4, '#ff6b1a');
  fire(c.paint, 77, 94, 2);
  c.scaled(4).png('dmg.png');
  c.scaled(8).png('dmg@2x.png', 144);
}

// Windows: the side of the first and last pages, 164x314, at twice its size.
{
  const c = new Canvas(82, 157);
  night(c, NIGHT, 80, 88);
  moon(c, 62, 50);
  c.logo(6, 10, 2);
  hills(c, 104, 6, 0.9, '#2c4354', '#22333f');
  hills(c, 126, 3, 2.2, '#35594a', '#263f38');
  house(c, 6, 103);
  tree(c, 66, 106);
  tree(c, 56, 111);
  fire(c.paint, 40, 141, 2);
  const by = 'XeroHost';
  pixelText(c.paint, by, Math.round((82 - pixelWidth(by)) / 2), 147, '#a9b4c8');
  c.scaled(4).bmp('windows-side.bmp');
}

// Windows: the corner of the rest of the pages, 150x57.
{
  const c = new Canvas(75, 28);
  c.paint(0, 0, 75, 28, '#15171b');
  c.logo(34, 6, 1);
  c.scaled(4).bmp('windows-top.bmp');
}
// Linux: the picture in the software centre, 1280x720.
{
  const c = new Canvas(160, 90);
  night(c, NIGHT, 90, 54);
  moon(c, 138, 8);
  c.logo(45, 16, 2);
  hills(c, 58, 6, 0.4, '#2c4354', '#22333f');
  hills(c, 74, 3, 2.2, '#35594a', '#263f38');
  tree(c, 8, 54);
  tree(c, 20, 57);
  tree(c, 146, 56);
  house(c, 108, 52);
  fire(c.paint, 75, 80, 2);
  c.scaled(8).png('linux.png');
}
console.log(`Drawn in ${out}`);
