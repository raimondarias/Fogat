/**
 * Original pixel art for banners, drawn by code: a small landscape per server
 * type. Deliberately generic, without any project's logo or game textures.
 */
export const SCENE_WIDTH = 160;
export const SCENE_HEIGHT = 48;

export type Scene =
  | 'Paper'
  | 'Purpur'
  | 'Leaf'
  | 'Arclight'
  | 'Spigot'
  | 'Folia'
  | 'Sponge'
  | 'Fabric'
  | 'NeoForge'
  | 'Forge'
  | 'Quilt'
  | 'Vanilla'
  | 'Bedrock'
  | 'Endstone'
  | 'Altay'
  | 'Chorus'
  | 'Soulshale'
  | 'Horizon'
  | 'modpack'
  | 'crossplay'
  | 'custom'
  | 'welcome';

export type Paint = (x: number, y: number, w: number, h: number, color: string) => void;

/** Same numbers every time, so a banner never changes between visits. */
function random(seed: number) {
  let state = seed;
  return () => {
    state = (state * 1103515245 + 12345) % 2147483648;
    return state / 2147483648;
  };
}

function sky(paint: Paint, colors: string[]) {
  const band = Math.ceil(SCENE_HEIGHT / colors.length);
  colors.forEach((color, i) => {
    paint(0, i * band, SCENE_WIDTH, band, color);
    // A dithered edge instead of a smooth gradient.
    const next = colors[i + 1];
    if (next) for (let x = i % 2; x < SCENE_WIDTH; x += 2) paint(x, (i + 1) * band - 1, 1, 1, next);
  });
}

function hills(paint: Paint, base: number, size: number, phase: number, top: string, body: string) {
  for (let x = 0; x < SCENE_WIDTH; x += 4) {
    const wave = Math.sin(x / 23 + phase) + Math.sin(x / 11 + phase * 2.3) / 2;
    const y = Math.round((base + wave * size) / 2) * 2;
    paint(x, y, 4, SCENE_HEIGHT - y, body);
    paint(x, y, 4, 2, top);
  }
}

function stars(paint: Paint, count: number, color: string, seed: number, frame: number) {
  const next = random(seed);
  for (let i = 0; i < count; i++) {
    const x = Math.floor(next() * SCENE_WIDTH);
    const y = Math.floor(next() * 24);
    // Each one goes out for a moment, never all at once.
    if ((Math.floor(frame / 3) + i * 5) % 19 !== 18) paint(x, y, 1, 1, color);
  }
}

/** Where something is after crossing the banner and coming in again on the left. */
function crossing(start: number, moved: number, width: number) {
  return ((start + width + Math.floor(moved)) % (SCENE_WIDTH + width)) - width;
}

function drift(paint: Paint, x: number, y: number, color: string, frame: number, pace = 5) {
  cloud(paint, crossing(x, frame / pace, 22), y, color);
}

/** Embers that rise from a line and start again. */
function embers(paint: Paint, count: number, from: number, height: number, colors: readonly [string, string], frame: number) {
  for (let i = 0; i < count; i++) {
    const rise = (frame + i * 11) % height;
    paint((i * 37 + 9 + Math.floor((frame + i * 11) / height) * 23 + (rise >> 2) % 3) % SCENE_WIDTH, from - rise, 1, 1, colors[i % 2] as string);
  }
}

export function cloud(paint: Paint, x: number, y: number, color: string) {
  paint(x + 4, y, 12, 2, color);
  paint(x, y + 2, 22, 3, color);
}

function tree(paint: Paint, x: number, y: number, leaf: string, light: string, trunk = '#5b3d25') {
  paint(x + 3, y + 8, 2, 6, trunk);
  paint(x, y + 3, 8, 5, leaf);
  paint(x + 2, y, 5, 3, leaf);
  paint(x + 2, y + 1, 2, 2, light);
  paint(x + 1, y + 4, 2, 1, light);
}

function house(paint: Paint, x: number, y: number, wall: string, roof: string, window: string) {
  paint(x + 2, y + 6, 16, 10, wall);
  for (let i = 0; i < 4; i++) paint(x + i * 2, y + 6 - i * 2, 20 - i * 4, 2, roof);
  paint(x + 5, y + 9, 3, 3, window);
  paint(x + 12, y + 10, 4, 6, roof);
}

function plane(paint: Paint, x: number, y: number) {
  paint(x + 8, y, 4, 1, '#ffffff');
  paint(x + 4, y + 1, 7, 1, '#ffffff');
  paint(x, y + 2, 9, 1, '#f1f6ff');
  paint(x + 4, y + 3, 4, 1, '#c5d6ea');
  paint(x + 5, y + 4, 2, 1, '#a9bfd8');
}

/** Flame from the outside in, its logs and its sparks. */
export const SOUL_FIRE = ['#1f7a7a', '#3fd0c9', '#c8fbf4', '#4a5369', '#2d3344'] as const;
const WOOD_FIRE = ['#ff6b1a', '#ffb020', '#fff0a8', '#6b4326', '#4a2d19'] as const;

export function fire(paint: Paint, x: number, y: number, frame: number, colors: readonly [string, string, string, string, string] = WOOD_FIRE) {
  const [outer, middle, core, log, under] = colors;
  const heights = [
    [3, 6, 9, 7, 4],
    [4, 8, 7, 9, 3],
    [2, 7, 10, 6, 5],
    [4, 6, 8, 8, 2],
  ][frame % 4] as number[];
  heights.forEach((h, i) => {
    paint(x + i * 2, y - h, 2, h, outer);
    if (h > 4) paint(x + i * 2, y - h + 3, 2, h - 3, middle);
    if (h > 7) paint(x + i * 2, y - h + 6, 2, h - 6, core);
  });
  paint(x - 2, y, 14, 2, log);
  paint(x, y + 1, 10, 2, under);
  // Sparks rise and start again.
  for (let i = 0; i < 4; i++) {
    const rise = (frame * 2 + i * 6) % 22;
    paint(x + 1 + ((i * 5 + frame) % 9), y - 10 - rise, 1, 1, i % 2 ? middle : outer);
  }
}

const scenes: Record<Scene, (paint: Paint, frame: number) => void> = {
  Vanilla(paint, frame) {
    sky(paint, ['#5aa9e6', '#74b9ec', '#8fc9f1', '#abd8f5', '#c6e6f8']);
    paint(128, 6, 10, 10, '#fff3b0');
    paint(130, 8, 6, 6, '#ffe066');
    drift(paint, 18, 8, '#ffffff', frame);
    drift(paint, 84, 5, '#f3f9ff', frame);
    hills(paint, 30, 5, 1, '#6fae58', '#548a45');
    hills(paint, 38, 3, 3, '#82c45c', '#7a5636');
    tree(paint, 34, 20, '#3f7d3a', '#58a04c');
    tree(paint, 104, 21, '#3f7d3a', '#58a04c');
    // Two birds, wings up and down.
    for (const [start, y, late] of [[62, 13, 0], [72, 17, 2]] as const) {
      const x = crossing(start, frame / 2, 6);
      const up = (frame + late) % 4 < 2 ? 1 : -1;
      paint(x + 2, y, 1, 1, '#2f5f86');
      paint(x, y - up, 2, 1, '#2f5f86');
      paint(x + 3, y - up, 2, 1, '#2f5f86');
    }
  },
  Bedrock(paint, frame) {
    // The bottom of the world: layers of stone, crystals and a little lava.
    sky(paint, ['#14161c', '#1a1e26', '#212630', '#2a303c', '#343b49']);
    const next = random(33);
    for (let y = 0; y < SCENE_HEIGHT; y += 6) {
      for (let x = 0; x < SCENE_WIDTH; x += 6) {
        const shade = next();
        if (shade > 0.62) paint(x, y, 6, 6, shade > 0.86 ? '#ffffff12' : '#00000022');
      }
    }
    for (const [x, h, w] of [[14, 13, 8], [40, 8, 6], [70, 17, 8], [101, 10, 6], [132, 15, 8]] as const) {
      paint(x, 0, w, h, '#0f1116');
      paint(x + 2, h, w - 4, 4, '#0f1116');
    }
    for (const [x, y, c, l] of [[28, 24, '#3fa7a0', '#9be8dd'], [88, 20, '#4d7cfe', '#a9c0ff'], [118, 27, '#3fa7a0', '#9be8dd']] as const) {
      paint(x, y, 4, 12, c);
      paint(x + 5, y + 4, 3, 8, c);
      paint(x - 4, y + 6, 3, 6, c);
      paint(x, y, 1, 12, l);
      paint(x + 5, y + 4, 1, 8, l);
      // A glint that goes down the crystal.
      const glint = (frame + x) % 24;
      if (glint < 11) paint(x + 1, y + glint, 3, 1, l);
    }
    for (const [x, from, late] of [[43, 12, 0], [104, 14, 13]] as const) {
      const fall = (frame + late) % 26;
      if (from + fall * 2 < 38) paint(x, from + fall * 2, 1, 2, '#7fc9e6');
    }
    hills(paint, 38, 3, 1.8, '#4b5363', '#2f3541');
    paint(52, 43, 30, 5, '#ff6b1a');
    paint(54 + (Math.floor(frame / 2) % 8), 43, 18, 1, '#ffb020');
    for (let i = 0; i < 3; i++) {
      const rise = (frame + i * 7) % 16;
      if (rise < 9) paint(57 + i * 9, 42 - rise, 1, 1, i % 2 ? '#ffb020' : '#ff6b1a');
    }
    for (let x = 0; x < SCENE_WIDTH; x += 10) paint(x + ((x / 10) % 3), 45, 6, 3, '#1b1f27');
  },
  Endstone(paint, frame) {
    // Pale islands that float in the dark, tied to each other by lights.
    sky(paint, ['#0d0a17', '#130f22', '#1a152e', '#221b3b', '#2b2249']);
    stars(paint, 34, '#b9a8e8', 57, frame);
    for (const [x, y, w] of [[6, 27, 40], [58, 20, 44], [116, 29, 38]] as const) {
      paint(x, y, w, 3, '#efecb9');
      paint(x, y + 3, w, 3, '#d9d596');
      for (let row = 0; row < 4; row++) {
        const cut = (row + 1) * 4;
        if (w > cut * 2) paint(x + cut, y + 6 + row * 3, w - cut * 2, 3, row % 2 ? '#a9a46c' : '#c6c184');
      }
      for (let at = x + 4; at < x + w - 3; at += 9) paint(at, y + 2 + (at % 3), 3, 1, '#b0ab74');
    }
    // What is added to it: a block of plugins on the biggest one.
    paint(72, 10, 16, 10, '#ff6b1a');
    paint(72, 10, 16, 3, '#ffb020');
    paint(75, 6, 3, 4, '#aab6c9');
    paint(82, 6, 3, 4, '#aab6c9');
    for (const [from, to, y] of [[46, 58, 25], [102, 116, 25]] as const) {
      for (let x = from; x < to; x += 3) paint(x, y, 2, 1, (x + frame) % 4 < 2 ? '#ffb020' : '#6a5a2c');
    }
  },
  Altay(paint, frame) {
    // High snowy mountains over a valley of fir trees.
    sky(paint, ['#3c78b8', '#568fca', '#78a9da', '#9dc4e8', '#c3ddf2']);
    drift(paint, 12, 6, '#ffffff', frame);
    drift(paint, 106, 10, '#eaf4fc', frame, 7);
    for (const [top, y, rock, shade] of [[34, 10, '#8795b3', '#73819f'], [122, 7, '#8795b3', '#73819f'], [78, 3, '#6f7f9c', '#5b6a86']] as const) {
      for (let row = 0; y + row * 2 < SCENE_HEIGHT; row++) {
        const half = 2 + row * 3;
        paint(top - half, y + row * 2, half, 2, rock);
        paint(top, y + row * 2, half, 2, shade);
        if (row < 5) {
          paint(top - half, y + row * 2, half - (row % 2), 2, '#ffffff');
          paint(top, y + row * 2, half - 1 - (row % 2), 2, '#d8e6f4');
        }
      }
    }
    hills(paint, 40, 2, 1.1, '#58a04c', '#3b7a4f');
    for (const x of [4, 15, 27, 44, 101, 117, 133, 148]) {
      const y = 31 + (x % 4);
      paint(x + 2, y, 1, 2, '#234f38');
      paint(x + 1, y + 2, 3, 3, '#2b6244');
      paint(x, y + 5, 5, 4, '#234f38');
      paint(x + 2, y + 9, 1, 2, '#5b3d25');
    }
  },
  Chorus(paint, frame) {
    // A garden of tall plants in flower, at night.
    sky(paint, ['#140d24', '#1e1436', '#2a1c4a', '#38265f', '#483176']);
    stars(paint, 26, '#e3bdf7', 73, frame);
    hills(paint, 40, 1.5, 0.4, '#d9d596', '#a9a46c');
    const flower = (x: number, y: number, open: boolean) => {
      paint(x - 2, y - 2, 5, 5, '#c58be8');
      paint(x - 1, y - 1, 3, 3, open ? '#ffffff' : '#e3bdf7');
      paint(x, y, 1, 1, '#ffd36b');
    };
    for (const [x, top, late] of [[22, 16, 0], [58, 9, 5], [97, 13, 9], [136, 18, 3]] as const) {
      paint(x - 1, top + 6, 4, 42 - top - 6, '#7d4aa0');
      paint(x - 1, top + 6, 1, 42 - top - 6, '#a06cc4');
      for (const [side, up] of [[-9, 5], [9, 9]] as const) {
        const y = top + 8 + up;
        paint(side < 0 ? x + side : x + 2, y, 9, 3, '#7d4aa0');
        paint(x + side, y - 7, 3, 8, '#7d4aa0');
        paint(x + side, y - 7, 1, 8, '#a06cc4');
        flower(x + side + 1, y - 9, (frame + late + up) % 16 < 8);
      }
      paint(x, top + 1, 2, 6, '#7d4aa0');
      flower(x + 1, top, (frame + late) % 16 >= 8);
    }
  },
  Soulshale(paint, frame) {
    // A valley of slate, cut in layers, with blue-green fires.
    sky(paint, ['#0b1417', '#0f1d21', '#14282c', '#1a3437', '#214143']);
    stars(paint, 18, '#7fc9c2', 29, frame);
    for (const [x, y, w] of [[0, 14, 34], [34, 24, 14], [108, 22, 16], [124, 10, 36]] as const) {
      paint(x, y, w, SCENE_HEIGHT - y, '#2b3242');
      for (let row = y; row < SCENE_HEIGHT; row += 5) {
        paint(x, row, w, 1, '#4a5369');
        for (let at = x + (row % 7); at < x + w - 2; at += 11) paint(at, row + 1, 1, 4, '#1d222e');
      }
    }
    hills(paint, 40, 2, 2.6, '#56607a', '#353d50');
    for (let x = 6; x < SCENE_WIDTH; x += 17) paint(x, 44 + (x % 3), 7, 1, '#232938');
    fire(paint, 58, 40, frame, SOUL_FIRE);
    fire(paint, 92, 43, frame + 2, SOUL_FIRE);
  },
  Horizon(paint, frame) {
    // The sun comes up over a flat sea, in the very middle.
    sky(paint, ['#141d3d', '#2c2f63', '#6a4378', '#b85f70', '#f09a5a']);
    stars(paint, 16, '#cfd6ff', 41, frame);
    drift(paint, 18, 9, '#8d5a86', frame, 9);
    drift(paint, 112, 13, '#a5627f', frame, 7);
    // Half a sun, one row at a time.
    [6, 10, 13, 15, 17, 18, 19, 20].forEach((half, i) => paint(80 - half, 22 + i, half * 2, 1, i < 3 ? '#fff0b8' : '#ffd36b'));
    paint(0, 30, SCENE_WIDTH, SCENE_HEIGHT - 30, '#1d3a63');
    paint(0, 30, SCENE_WIDTH, 1, '#ffb871');
    for (let row = 0; row < 5; row++) {
      const half = 17 - row * 3 + ((Math.floor(frame / 5) + row) % 3);
      paint(80 - half, 32 + row * 3, half * 2, 1, row % 2 ? '#f09a5a' : '#ffd36b');
    }
    for (const [x, y, w] of [[8, 34, 9], [128, 36, 12], [32, 41, 7], [108, 44, 10]] as const) {
      paint(x + (Math.floor(frame / 6) % 4), y, w, 1, '#35608f');
    }
    paint(0, 40, 16, 8, '#12233f');
    paint(16, 43, 9, 5, '#12233f');
    paint(142, 39, 18, 9, '#12233f');
    paint(134, 44, 8, 4, '#12233f');
  },
  Paper(paint, frame) {
    sky(paint, ['#2f6db5', '#4384ca', '#5e9cdb', '#80b5e8', '#a9d0f3']);
    drift(paint, 4, 14, '#dcebfa', frame);
    drift(paint, 112, 7, '#eef6ff', frame);
    hills(paint, 36, 4, 2, '#4d8f7a', '#3b7263');
    hills(paint, 42, 2, 5, '#5fae7f', '#437f5e');
    for (const [start, y, pace] of [[42, 10, 1], [78, 19, 1.6], [16, 23, 2.2]] as const) {
      const x = crossing(start, frame / pace, 34);
      const height = y + Math.round(Math.sin((frame + start) / 9) * 2);
      plane(paint, x + 14, height);
      for (let i = 0; i < 3; i++) paint(x + 9 - i * 5, height + 3 + (i >> 1), 3, 1, '#cfe2f6');
    }
  },
  Purpur(paint, frame) {
    sky(paint, ['#1b1035', '#2a1850', '#3d226e', '#57308f', '#7843ad']);
    stars(paint, 40, '#d9c2ff', 7, frame);
    // A crescent moon, one row at a time.
    [[2, 4], [1, 3], [0, 3], [0, 3], [0, 4], [1, 7], [2, 5]].forEach(([from = 0, w = 0], i) => paint(24 + from, 6 + i, w, 1, '#efe2ff'));
    hills(paint, 34, 4, 4, '#8a52c4', '#5b3190');
    for (const [x, h] of [[66, 24], [76, 16], [104, 28], [114, 18], [140, 20]] as const) {
      paint(x, SCENE_HEIGHT - h, 8, h, '#a86bd6');
      paint(x, SCENE_HEIGHT - h, 2, h, '#c993ec');
      paint(x - 2, SCENE_HEIGHT - h - 2, 12, 3, '#d9a8f5');
      for (let y = SCENE_HEIGHT - h + 5; y < 44; y += 6) {
        const lit = (Math.floor(frame / 8) + x + y) % 7 !== 3;
        paint(x + 4, y, 2, 3, lit ? '#ffd98a' : '#8a52c4');
      }
    }
    embers(paint, 9, 44, 34, ['#e9b8ff', '#c77dff'], frame);
    hills(paint, 43, 2, 1, '#6c3da3', '#452570');
  },
  Leaf(paint, frame) {
    // A forest morning with falling leaves.
    sky(paint, ['#2e7f72', '#3e9684', '#58ab96', '#7cc0a6', '#a8d6bd']);
    drift(paint, 14, 8, '#e8f7ee', frame);
    drift(paint, 94, 12, '#dff3e8', frame);
    hills(paint, 32, 4, 1.5, '#4f9c6a', '#3a7d55');
    hills(paint, 40, 2, 3.2, '#6ab77e', '#4a8f62');
    tree(paint, 20, 20, '#2f7a4a', '#5fb36f');
    tree(paint, 56, 18, '#2c7043', '#54a767');
    tree(paint, 118, 22, '#2f7a4a', '#5fb36f');
    tree(paint, 138, 24, '#28633b', '#4b9a5c');
    for (const [x, y, color] of [
      [44, 14, '#d6f5b0'],
      [86, 22, '#b6e88d'],
      [106, 10, '#d6f5b0'],
      [10, 30, '#b6e88d'],
      [150, 18, '#d6f5b0'],
    ] as const) {
      paint(x, y, 2, 1, color);
    }
    for (let i = 0; i < 5; i++) {
      const x = (24 + i * 29 + ((frame + i * 7) % 11)) % SCENE_WIDTH;
      const y = 8 + ((i * 13 + frame) % 22);
      paint(x, y, 2, 1, '#d9f2a8');
    }
  },
  Arclight(paint, frame) {
    // An arch of golden and cyan light between dusk hills.
    sky(paint, ['#1a1433', '#2b1d4a', '#442a66', '#6a3e7d', '#9b5f8f']);
    stars(paint, 28, '#f3d7ff', 7, frame);
    hills(paint, 34, 4, 2.2, '#5a4070', '#3d2b52');
    paint(62, 24, 36, 16, '#101226');
    paint(64, 26, 32, 12, '#1d2c4a');
    for (let y = 28; y < 38; y += 4) {
      paint(64 + ((y + frame) % 3) * 4, y, 4, 2, '#ffb020');
    }
    paint(58, 20, 44, 2, '#ff8a2a');
    paint(56, 22, 48, 2, '#ffd27a');
    paint(58, 24, 4, 18, '#3b2b5e');
    paint(98, 24, 4, 18, '#3b2b5e');
    paint(64, 26, 32, 2, '#3fc3c9');
    paint(72, 34, 8, 2, '#ffd27a');
    hills(paint, 42, 2, 4.2, '#2b2144', '#1d1630');
    fire(paint, 24, 42, frame, ['#ffb020', '#ffd27a', '#fff0c2', '#5b3d25', '#3b2b5e']);
  },
  Spigot(paint, frame) {
    // A harbour workshop with a barrel and its tap.
    sky(paint, ['#1c2a3a', '#263c52', '#33546f', '#4c7591', '#7ba7bd']);
    drift(paint, 10, 8, '#b9d6e3', frame);
    drift(paint, 108, 6, '#cfe4ed', frame);
    hills(paint, 34, 3, 1.2, '#3f6670', '#2a4a55');
    paint(0, 40, SCENE_WIDTH, 8, '#2b3340');
    paint(0, 40, SCENE_WIDTH, 2, '#445160');
    for (let x = 8; x < SCENE_WIDTH; x += 22) paint(x, 42, 2, 6, '#20262f');
    paint(60, 24, 28, 18, '#7a4d2b');
    paint(60, 24, 28, 3, '#9c673a');
    paint(60, 34, 28, 2, '#4f301a');
    paint(64, 27, 20, 12, '#8a5a33');
    paint(60, 24, 3, 18, '#5e3a20');
    paint(85, 24, 3, 18, '#5e3a20');
    paint(84, 30, 8, 3, '#c98b3f');
    paint(90, 30, 3, 6, '#c98b3f');
    // The tap drips and the puddle opens with every drop.
    const drop = frame % 8;
    paint(90, 36 + Math.min(drop, 3), 2, drop < 4 ? 2 : 0, '#7fe1e6');
    const ring = drop < 4 ? 6 : 6 + (drop - 3) * 2;
    paint(91 - ring / 2, 40, ring, 1, '#7fe1e6');
    for (let i = 0; i < 6; i++) paint(crossing(i * 28, frame / 2, 8), 44 + (i % 2) * 2, 8, 1, '#3d5468');
    paint(18, 30, 14, 12, '#5a4632');
    paint(18, 30, 14, 2, '#7a6045');
    paint(24, 30, 2, 12, '#3b2d20');
    paint(112, 32, 18, 10, '#4a3a2a');
    paint(112, 32, 18, 2, '#6d5740');
    for (const [x, y, late] of [[40, 26, 0], [104, 24, 5]] as const) {
      const dim = (frame + late) % 11 === 9;
      paint(x, y + 3, 2, 40 - y - 3, '#20262f');
      paint(x, y, 2, 3, dim ? '#c98b3f' : '#ffb020');
      if (!dim) paint(x - 1, y - 1, 4, 5, '#ffb02033');
    }
  },
  Folia(paint, frame) {
    // Patchwork fields split into regions, under a windmill and bright sky.
    sky(paint, ['#2a6f97', '#3b8bb8', '#5aaed3', '#87cfe8', '#c0ebf5']);
    paint(124, 6, 10, 10, '#fff1b8');
    paint(126, 8, 6, 6, '#ffe27a');
    drift(paint, 16, 6, '#f3fbff', frame);
    drift(paint, 86, 10, '#e8f6ff', frame);
    hills(paint, 30, 4, 0.8, '#4e9a7f', '#3b7a67');
    const fields = ['#7dbf6a', '#e0b85a', '#6aa98c', '#c98f5a', '#87b86a', '#d6a55c'];
    const next = random(41);
    for (let y = 38; y < SCENE_HEIGHT; y += 5) {
      for (let x = 0; x < SCENE_WIDTH; x += 20) {
        const color = fields[Math.floor(next() * fields.length)] as string;
        paint(x, y, 20, 5, color);
        paint(x, y, 20, 1, '#ffffff33');
        paint(x, y + 4, 20, 1, '#00000022');
      }
    }
    for (let x = 20; x < SCENE_WIDTH; x += 40) paint(x, 36, 1, 12, '#ffffff55');
    paint(72, 24, 3, 14, '#5b3d25');
    paint(70, 22, 7, 2, '#f3f0e4');
    paint(66, 20, 5, 2, '#f3f0e4');
    paint(76, 24, 5, 2, '#f3f0e4');
    paint(70, 26, 4, 5, '#e8e2d0');
    paint(73, 26, 1, 5, '#ffffff');
    for (let i = 0; i < 6; i++) {
      const x = (8 + i * 27 + ((frame + i) % 9)) % SCENE_WIDTH;
      paint(x, 8 + ((i * 5) % 12), 2, 1, '#ffffffcc');
    }
  },
  Sponge(paint, frame) {
    // A porous yellow rock in a clear lagoon with rising bubbles.
    sky(paint, ['#0f3b4a', '#14566a', '#1d7489', '#2a94a6', '#43b3bd']);
    for (let y = 4; y < 26; y += 7) {
      paint(0, y, SCENE_WIDTH, 1, '#7fe0e6');
      paint((y * 7) % 30, y + 2, 40, 1, '#9ef0ee');
    }
    hills(paint, 38, 2, 2.8, '#d9b85a', '#b8933f');
    paint(0, 44, SCENE_WIDTH, 4, '#0c2630');
    paint(54, 24, 44, 22, '#e8c34a');
    paint(54, 24, 44, 3, '#ffe27a');
    paint(54, 43, 44, 3, '#b8902d');
    for (const [x, y, w, h] of [
      [60, 29, 5, 4],
      [70, 27, 4, 4],
      [79, 31, 6, 5],
      [88, 28, 4, 3],
      [66, 36, 4, 5],
      [78, 38, 5, 3],
      [89, 37, 4, 4],
      [58, 36, 3, 3],
    ] as const) {
      paint(x, y, w, h, '#b08a2a');
      paint(x, y, w, 1, '#8e6c1c');
    }
    for (let i = 0; i < 7; i++) {
      const x = 12 + i * 21 + ((i * 7) % 5);
      const y = 36 - ((frame * 2 + i * 9) % 30);
      paint(x, Math.max(4, y), 2, 2, '#b9f7fb');
    }
    paint(18, 38, 3, 8, '#ff8a6a');
    paint(15, 40, 3, 3, '#ff8a6a');
    paint(21, 42, 3, 3, '#ff8a6a');
    paint(118, 37, 3, 9, '#7fd6c2');
    paint(115, 40, 3, 3, '#7fd6c2');
    paint(121, 38, 3, 3, '#7fd6c2');
  },
  Fabric(paint, frame) {
    sky(paint, ['#cdb691', '#d7c3a1', '#e1d0b2', '#eadcc3', '#f1e7d4']);
    // Threads crossing over and under.
    for (let y = 4; y < SCENE_HEIGHT; y += 8) {
      paint(0, y, SCENE_WIDTH, 3, y % 16 === 4 ? '#b08d5f' : '#c4a679');
      paint(0, y, SCENE_WIDTH, 1, '#dcc49b');
    }
    for (let x = 4; x < SCENE_WIDTH; x += 12) {
      for (let y = (x / 4) % 2 ? 0 : 8; y < SCENE_HEIGHT; y += 16) {
        paint(x, y, 4, 11, '#8f6f48');
        paint(x, y, 1, 11, '#a98a60');
      }
    }
    // A needle sews across, rests, and begins again.
    const sewn = Math.min(26, (frame + 26) % 56);
    for (let i = 0; i < sewn; i++) if (i % 4 !== 3) paint(70 + i * 2, 38 - i, 3, 2, '#6e4f33');
    for (let i = 0; i < 7; i++) paint(70 + (sewn + i) * 2, 38 - sewn - i, 3, 1, i ? '#fffdf6' : '#8d99ad');
    // Light passing over the cloth.
    const shine = crossing(20, frame * 2, 60);
    for (let y = 0; y < SCENE_HEIGHT; y += 4) paint(shine + 24 - y / 2, y, 10, 4, '#ffffff1f');
  },
  NeoForge(paint, frame) {
    sky(paint, ['#3a1d2b', '#6a2c2f', '#a04630', '#d2692f', '#f2953c']);
    const glow = Math.floor(frame / 6) % 2;
    paint(74 - glow, 15 - glow, 14 + glow * 2, 14 + glow * 2, '#ffd27a');
    paint(77, 18, 8, 8, '#fff0c2');
    for (const [start, y, w] of [[20, 14, 26], [96, 20, 34], [130, 9, 18]] as const) {
      paint(crossing(start, frame / 6, w), y, w, 1, '#ffc14d');
    }
    hills(paint, 31, 5, 0.6, '#8c3f2c', '#5e2a25');
    hills(paint, 38, 3, 2.4, '#4c2325', '#341a1f');
    paint(0, 44, SCENE_WIDTH, 4, '#ff7a1f');
    for (let x = 0; x < SCENE_WIDTH + 9; x += 9) paint(x - 9 + (Math.floor(frame / 2) % 9), 44, 5, 1, '#ffc14d');
    embers(paint, 12, 43, 26, ['#ffc14d', '#ff7a1f'], frame);
    tree(paint, 20, 23, '#2c171d', '#4c2325', '#2c171d');
    tree(paint, 128, 22, '#2c171d', '#4c2325', '#2c171d');
  },
  Forge(paint, frame) {
    sky(paint, ['#161c28', '#1b2433', '#212d40', '#28384f', '#30445f']);
    for (let y = 0; y < SCENE_HEIGHT; y += 8) {
      for (let x = (y / 8) % 2 ? -8 : 0; x < SCENE_WIDTH; x += 16) {
        paint(x, y, 15, 7, '#26324a');
        paint(x, y, 15, 1, '#324263');
      }
    }
    paint(20, 16, 26, 32, '#10151f');
    paint(23, 26, 20, 22, '#ff6b1a');
    for (let i = 0; i < 7; i++) {
      const h = 12 + ((i * 5 + frame * 3) % 7);
      paint(26 + i * 2, 48 - h, 2, h, '#ffb020');
      if (i > 1 && i < 5) paint(26 + i * 2, 53 - h, 2, h - 5, '#fff0a8');
    }
    paint(84, 24, 40, 6, '#8b98ad');
    paint(84, 24, 40, 1, '#b9c4d6');
    paint(76, 25, 8, 3, '#8b98ad');
    paint(96, 30, 16, 6, '#667389');
    paint(90, 36, 28, 5, '#7b879c');
    paint(0, 41, SCENE_WIDTH, 7, '#131a26');
    // The hammer falls, and the iron throws sparks.
    const beat = (frame + 5) % 10;
    const lift = [0, 1, 4, 8, 11, 12, 12, 12, 11, 5][beat] as number;
    paint(92, 22, 18, 2, '#ff6b1a');
    paint(94, 22, 12, 1, '#ffb020');
    paint(96, 15 - lift, 10, 7, '#667389');
    paint(96, 15 - lift, 10, 1, '#b9c4d6');
    paint(106, 17 - lift, 26, 2, '#7a4d2b');
    if (beat < 5) {
      for (const [x, y] of [[-3, -1], [3, -1], [-2, -2], [2, -2], [-4, 0], [4, 0]] as const) {
        paint(100 + x * (beat * 2 + 2), 20 + y * beat * 2 + beat * beat / 2, 2, 2, beat < 3 ? '#ffb020' : '#ff6b1a');
      }
    }
    embers(paint, 5, 26, 24, ['#ffb020', '#ff6b1a'], frame);
  },
  Quilt(paint, frame) {
    const colors = ['#9b5de5', '#5e60ce', '#00a6a6', '#f15bb5', '#4d7cfe', '#c77dff'];
    const next = random(21);
    for (let y = 0; y < SCENE_HEIGHT; y += 16) {
      for (let x = 0; x < SCENE_WIDTH; x += 16) {
        paint(x, y, 16, 16, colors[Math.floor(next() * colors.length)] as string);
        const inner = colors[Math.floor(next() * colors.length)] as string;
        if (next() > 0.5) for (let i = 0; i < 6; i++) paint(x + 8 - i, y + 2 + i, i * 2, 1, inner);
        else paint(x + 5, y + 5, 6, 6, inner);
        // The stitches run along the seams and a light crosses the patches.
        for (let i = 1; i < 16; i += 4) {
          paint(x + ((i + (frame >> 1)) % 15), y, 2, 1, '#ffffff66');
          paint(x, y + ((i + (frame >> 1)) % 15), 1, 2, '#ffffff66');
        }
        if ((x / 16 + y / 16 + 14 - (Math.floor(frame / 2) % 15)) % 15 === 0) paint(x, y, 16, 16, '#ffffff2e');
      }
    }
  },
  modpack(paint, frame) {
    sky(paint, ['#123a3d', '#17504f', '#1e6a60', '#2c8a70', '#4bab7f']);
    stars(paint, 22, '#c8f5dd', 13, frame);
    hills(paint, 35, 4, 1.4, '#2f7d5b', '#1f5a45');
    // One box hops after another.
    const hop = Math.floor(frame / 5) % 7;
    const boxes = [
      [48, 26, '#c9782f', '#e8a04f'],
      [64, 30, '#4d7cfe', '#80a2ff'],
      [80, 24, '#a86bd6', '#c993ec'],
      [96, 29, '#d2453d', '#ee7168'],
    ] as const;
    boxes.forEach(([x, ground, c, l], i) => {
      const y = ground - (hop === i + 1 ? ([2, 4, 5, 4, 2][frame % 5] as number) : 0);
      paint(x, y, 14, 14, c);
      paint(x, y, 14, 3, l);
      paint(x + 5, y, 4, 14, l);
    });
    embers(paint, 6, 40, 30, ['#c8f5dd', '#8fe0b8'], frame);
    hills(paint, 43, 1, 3, '#46a06f', '#256b4f');
  },
  crossplay(paint, frame) {
    // Two lands, one of day and one underground, joined by a bridge.
    sky(paint, ['#274b7a', '#3a69a0', '#5288bd', '#74a8d2', '#9cc8e2']);
    drift(paint, 30, 6, '#ffffff', frame);
    drift(paint, 112, 10, '#e8f3fb', frame, 7);
    for (let x = 0; x < 58; x += 2) {
      const y = 28 + Math.round(Math.sin(x / 9) * 1.5);
      paint(x, y, 2, 24, '#7a5636');
      paint(x, y, 2, 3, '#82c45c');
      paint(x, y + 3, 2, 1, '#548a45');
    }
    for (let x = 102; x < SCENE_WIDTH; x += 2) {
      const y = 28 + Math.round(Math.cos(x / 8) * 1.5);
      paint(x, y, 2, 24, '#3b4352');
      paint(x, y, 2, 3, '#5f6b80');
    }
    tree(paint, 10, 15, '#3f7d3a', '#58a04c');
    house(paint, 28, 12, '#a97c50', '#7a3f2c', '#ffe08a');
    for (const [x, y, c, l] of [[122, 19, '#3fa7a0', '#9be8dd'], [144, 17, '#4d7cfe', '#a9c0ff']] as const) {
      paint(x, y, 4, 11, c);
      paint(x + 5, y + 4, 3, 7, c);
      paint(x, y, 1, 11, l);
    }
    // Water below, and the planks over it.
    paint(56, 41, 48, 7, '#2f6fa8');
    for (let x = 58; x < 102; x += 8) paint(x + (Math.floor(frame / 3) % 6), 42 + (x % 3), 3, 1, '#7db9e0');
    paint(54, 29, 52, 3, '#8a6238');
    for (let x = 54; x < 106; x += 4) paint(x, 29, 1, 3, '#5f4125');
    for (let x = 56; x < 106; x += 12) {
      paint(x, 23, 1, 6, '#5f4125');
      paint(x, 32, 2, 10, '#5f4125');
    }
    paint(54, 24, 52, 1, '#a97c50');
    // Two of them cross at once, each one from their side.
    const way = frame % 88;
    const walk = way < 44 ? way : 88 - way;
    for (const [x, body, head] of [[56 + walk, '#3f9bd8', '#e0ac7c'], [100 - walk, '#ff6b1a', '#c98e5f']] as const) {
      const hop = Math.floor(frame / 2) % 2;
      paint(x, 19 - hop, 4, 4, head);
      paint(x, 23 - hop, 4, 4, body);
      paint(x + (hop ? 0 : 2), 27 - hop, 2, 2 + hop, '#2d3344');
    }
  },
  custom(paint, frame) {
    // A workshop at night, where somebody makes their own.
    sky(paint, ['#1b1f2a', '#20263a', '#28304a', '#323b57', '#3d4664']);
    stars(paint, 26, '#c9d4ff', 41, frame);
    hills(paint, 36, 3, 0.9, '#39435f', '#2b3349');
    paint(40, 14, 80, 30, '#6b4a2f');
    for (let y = 14; y < 44; y += 5) paint(40, y, 80, 1, '#543823');
    paint(36, 10, 88, 4, '#3a2a22');
    paint(40, 7, 80, 3, '#4a362b');
    paint(46, 19, 14, 10, '#ffd98a');
    paint(52, 19, 2, 10, '#543823');
    paint(46, 23, 14, 1, '#543823');
    for (const [x, c] of [[98, '#8fa3bf'], [105, '#e8a04f'], [112, '#8fa3bf']] as const) {
      paint(x, 18, 2, 8, '#8a6238');
      paint(x - 1, 18, 4, 3, c);
    }
    paint(64, 36, 34, 3, '#a97c50');
    paint(66, 39, 3, 7, '#7a5636');
    paint(93, 39, 3, 7, '#7a5636');
    // The cube that is being made, and the hammer on it.
    paint(75, 26, 10, 10, '#ff6b1a');
    paint(75, 26, 10, 3, '#ffb020');
    paint(77, 30, 2, 2, '#15171b');
    paint(81, 30, 2, 2, '#15171b');
    const beat = frame % 8;
    const up = [0, 3, 6, 8, 8, 5, 2, 0][beat] as number;
    paint(86, 19 - up, 7, 4, '#aab6c9');
    paint(91, 21 - up, 9, 2, '#8a6238');
    if (beat === 0 || beat === 7) {
      for (const [x, y] of [[83, 22], [88, 24], [72, 23], [79, 20]] as const) paint(x, y, 1, 1, '#fff0a8');
    }
    hills(paint, 45, 1, 2, '#4a5577', '#343d58');
  },
  welcome(paint, frame) {
    sky(paint, ['#0f1424', '#151c33', '#1e2745', '#2b3358', '#463b5f']);
    stars(paint, 46, '#cdd8ff', 7, frame);
    paint(132, 6, 9, 9, '#f5f1dc');
    paint(134, 8, 2, 2, '#d8d2b8');
    paint(138, 11, 2, 2, '#d8d2b8');
    hills(paint, 30, 5, 0.4, '#2c4354', '#22333f');
    hills(paint, 38, 2, 2.2, '#35594a', '#263f38');
    tree(paint, 12, 23, '#1f3d36', '#2d5548');
    tree(paint, 26, 25, '#1f3d36', '#2d5548');
    tree(paint, 146, 24, '#1f3d36', '#2d5548');
    house(paint, 108, 24, '#7a5538', '#3e2a24', frame % 4 === 3 ? '#ffc861' : '#ffd98a');
    paint(66, 40, 34, 2, '#5d5236');
    fire(paint, 78, 40, frame);
  },
};

export function drawScene(context: CanvasRenderingContext2D, scene: Scene, frame = 0): void {
  scenes[scene](
    (x, y, w, h, color) => {
      context.fillStyle = color;
      context.fillRect(x, y, w, h);
    },
    frame,
  );
}
