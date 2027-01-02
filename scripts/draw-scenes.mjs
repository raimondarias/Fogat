// Draws the landscapes of the app as pictures for the invitation page, which
// has no other use for the code that draws them. Run it when they change:
// node scripts/draw-scenes.mjs
import { mkdirSync, writeFileSync } from 'node:fs';
import { crc32, deflateSync } from 'node:zlib';

import { drawScene, SCENE_HEIGHT, SCENE_WIDTH } from '../apps/desktop-frontend/src/pixelScenes.ts';
import { SCENES } from '../apps/join/invite.js';

const NAMES = ['welcome', 'Vanilla', 'Paper', 'Purpur', 'Leaf', 'Arclight', 'Spigot', 'Folia', 'Sponge', 'Fabric', 'Quilt', 'Forge', 'NeoForge', 'Soulshale', 'Horizon', 'Bedrock', 'Endstone', 'Altay', 'Chorus', 'modpack'];
const folder = new URL('../apps/join/scenes/', import.meta.url);
mkdirSync(folder, { recursive: true });

function chunk(kind, data) {
  const body = Buffer.concat([Buffer.from(kind), data]);
  const [length, sum] = [Buffer.alloc(4), Buffer.alloc(4)];
  length.writeUInt32BE(data.length);
  sum.writeUInt32BE(crc32(body));
  return Buffer.concat([length, body, sum]);
}

for (const name of SCENES) {
  // One byte before each row says that it is not filtered.
  const row = SCENE_WIDTH * 3 + 1;
  const pixels = Buffer.alloc(row * SCENE_HEIGHT);
  const canvas = {
    fillStyle: '#000000',
    fillRect(x, y, w, h) {
      if (!/^#(?:[0-9a-f]{6}|[0-9a-f]{8})$/i.test(this.fillStyle)) throw new Error(`${name}: ${this.fillStyle}`);
      const [r, g, b, a = 255] = Buffer.from(this.fillStyle.slice(1), 'hex');
      for (let j = Math.max(0, Math.round(y)); j < Math.min(SCENE_HEIGHT, Math.round(y + h)); j++)
        for (let i = Math.max(0, Math.round(x)); i < Math.min(SCENE_WIDTH, Math.round(x + w)); i++) {
          const at = j * row + 1 + i * 3;
          [r, g, b].forEach((one, k) => (pixels[at + k] = Math.round((one * a + pixels[at + k] * (255 - a)) / 255)));
        }
    },
  };
  drawScene(canvas, NAMES.find((one) => one.toLowerCase() === name));
  const header = Buffer.alloc(13);
  header.writeUInt32BE(SCENE_WIDTH, 0);
  header.writeUInt32BE(SCENE_HEIGHT, 4);
  header.set([8, 2, 0, 0, 0], 8);
  const file = Buffer.concat([Buffer.from('\x89PNG\r\n\x1a\n', 'latin1'), chunk('IHDR', header), chunk('IDAT', deflateSync(pixels, { level: 9 })), chunk('IEND', Buffer.alloc(0))]);
  writeFileSync(new URL(`${name}.png`, folder), file);
}
console.log(`${SCENES.length} landscapes`);
