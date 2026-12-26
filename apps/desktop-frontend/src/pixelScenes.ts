/**
 * Original pixel art for banners, drawn by code: a small landscape per server
 * type. Deliberately generic, without any project's logo or game textures.
 */
export const SCENE_WIDTH = 160;
export const SCENE_HEIGHT = 48;

export type Scene =
  | 'Paper'
  | 'Purpur'
  | 'Fabric'
  | 'NeoForge'
  | 'Forge'
  | 'Quilt'
  | 'Vanilla'
  | 'Bedrock'
  | 'Soulshale'
  | 'modpack'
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

function stars(paint: Paint, count: number, color: string, seed = 7) {
  const next = random(seed);
  for (let i = 0; i < count; i++) {
    paint(Math.floor(next() * SCENE_WIDTH), Math.floor(next() * 24), 1, 1, color);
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
  Vanilla(paint) {
    sky(paint, ['#5aa9e6', '#74b9ec', '#8fc9f1', '#abd8f5', '#c6e6f8']);
    paint(128, 6, 10, 10, '#fff3b0');
    paint(130, 8, 6, 6, '#ffe066');
    cloud(paint, 18, 8, '#ffffff');
    cloud(paint, 84, 5, '#f3f9ff');
    hills(paint, 30, 5, 1, '#6fae58', '#548a45');
    hills(paint, 38, 3, 3, '#82c45c', '#7a5636');
    tree(paint, 34, 20, '#3f7d3a', '#58a04c');
    tree(paint, 104, 21, '#3f7d3a', '#58a04c');
  },
  Bedrock(paint) {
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
    }
    hills(paint, 38, 3, 1.8, '#4b5363', '#2f3541');
    paint(52, 43, 30, 5, '#ff6b1a');
    paint(54, 43, 18, 1, '#ffb020');
    for (let x = 0; x < SCENE_WIDTH; x += 10) paint(x + ((x / 10) % 3), 45, 6, 3, '#1b1f27');
  },
  Soulshale(paint, frame) {
    // A valley of slate, cut in layers, with blue-green fires.
    sky(paint, ['#0b1417', '#0f1d21', '#14282c', '#1a3437', '#214143']);
    stars(paint, 18, '#7fc9c2', 29);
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
  Paper(paint) {
    sky(paint, ['#2f6db5', '#4384ca', '#5e9cdb', '#80b5e8', '#a9d0f3']);
    cloud(paint, 4, 14, '#dcebfa');
    cloud(paint, 112, 7, '#eef6ff');
    hills(paint, 36, 4, 2, '#4d8f7a', '#3b7263');
    hills(paint, 42, 2, 5, '#5fae7f', '#437f5e');
    plane(paint, 56, 10);
    plane(paint, 92, 19);
    plane(paint, 30, 23);
    for (const [x, y] of [[48, 13], [43, 14], [38, 16], [84, 22], [79, 23], [22, 26]] as const) {
      paint(x, y, 3, 1, '#cfe2f6');
    }
  },
  Purpur(paint) {
    sky(paint, ['#1b1035', '#2a1850', '#3d226e', '#57308f', '#7843ad']);
    stars(paint, 40, '#d9c2ff');
    paint(24, 7, 8, 8, '#efe2ff');
    paint(27, 7, 5, 5, '#2a1850');
    hills(paint, 34, 4, 4, '#8a52c4', '#5b3190');
    for (const [x, h] of [[66, 24], [76, 16], [104, 28], [114, 18], [140, 20]] as const) {
      paint(x, SCENE_HEIGHT - h, 8, h, '#a86bd6');
      paint(x, SCENE_HEIGHT - h, 2, h, '#c993ec');
      paint(x - 2, SCENE_HEIGHT - h - 2, 12, 3, '#d9a8f5');
      for (let y = SCENE_HEIGHT - h + 5; y < 44; y += 6) paint(x + 4, y, 2, 3, '#ffd98a');
    }
    hills(paint, 43, 2, 1, '#6c3da3', '#452570');
  },
  Fabric(paint) {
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
    for (let i = 0; i < 26; i++) paint(70 + i * 2, 38 - i, 3, 2, '#6e4f33');
    paint(120, 11, 4, 2, '#fff8ea');
  },
  NeoForge(paint) {
    sky(paint, ['#3a1d2b', '#6a2c2f', '#a04630', '#d2692f', '#f2953c']);
    paint(74, 15, 14, 14, '#ffd27a');
    paint(77, 18, 8, 8, '#fff0c2');
    hills(paint, 31, 5, 0.6, '#8c3f2c', '#5e2a25');
    hills(paint, 38, 3, 2.4, '#4c2325', '#341a1f');
    paint(0, 44, SCENE_WIDTH, 4, '#ff7a1f');
    for (let x = 0; x < SCENE_WIDTH; x += 9) paint(x, 44, 5, 1, '#ffc14d');
    tree(paint, 20, 23, '#2c171d', '#4c2325', '#2c171d');
    tree(paint, 128, 22, '#2c171d', '#4c2325', '#2c171d');
  },
  Forge(paint) {
    sky(paint, ['#161c28', '#1b2433', '#212d40', '#28384f', '#30445f']);
    for (let y = 0; y < SCENE_HEIGHT; y += 8) {
      for (let x = (y / 8) % 2 ? -8 : 0; x < SCENE_WIDTH; x += 16) {
        paint(x, y, 15, 7, '#26324a');
        paint(x, y, 15, 1, '#324263');
      }
    }
    paint(20, 16, 26, 32, '#10151f');
    paint(23, 26, 20, 22, '#ff6b1a');
    paint(26, 31, 14, 17, '#ffb020');
    paint(30, 37, 6, 11, '#fff0a8');
    paint(84, 24, 40, 6, '#8b98ad');
    paint(84, 24, 40, 1, '#b9c4d6');
    paint(76, 25, 8, 3, '#8b98ad');
    paint(96, 30, 16, 6, '#667389');
    paint(90, 36, 28, 5, '#7b879c');
    paint(0, 41, SCENE_WIDTH, 7, '#131a26');
    for (const [x, y] of [[98, 18], [104, 13], [112, 17], [92, 12], [118, 10], [52, 22], [58, 14]] as const) {
      paint(x, y, 2, 2, '#ffb020');
    }
  },
  Quilt(paint) {
    const colors = ['#9b5de5', '#5e60ce', '#00a6a6', '#f15bb5', '#4d7cfe', '#c77dff'];
    const next = random(21);
    for (let y = 0; y < SCENE_HEIGHT; y += 16) {
      for (let x = 0; x < SCENE_WIDTH; x += 16) {
        paint(x, y, 16, 16, colors[Math.floor(next() * colors.length)] as string);
        const inner = colors[Math.floor(next() * colors.length)] as string;
        if (next() > 0.5) for (let i = 0; i < 6; i++) paint(x + 8 - i, y + 2 + i, i * 2, 1, inner);
        else paint(x + 5, y + 5, 6, 6, inner);
        for (let i = 1; i < 16; i += 4) {
          paint(x + i, y, 2, 1, '#ffffff66');
          paint(x, y + i, 1, 2, '#ffffff66');
        }
      }
    }
  },
  modpack(paint) {
    sky(paint, ['#123a3d', '#17504f', '#1e6a60', '#2c8a70', '#4bab7f']);
    stars(paint, 22, '#c8f5dd', 13);
    hills(paint, 35, 4, 1.4, '#2f7d5b', '#1f5a45');
    for (const [x, y, c, l] of [
      [48, 26, '#c9782f', '#e8a04f'],
      [64, 30, '#4d7cfe', '#80a2ff'],
      [80, 24, '#a86bd6', '#c993ec'],
      [96, 29, '#d2453d', '#ee7168'],
    ] as const) {
      paint(x, y, 14, 14, c);
      paint(x, y, 14, 3, l);
      paint(x + 5, y, 4, 14, l);
    }
    hills(paint, 43, 1, 3, '#46a06f', '#256b4f');
  },
  welcome(paint, frame) {
    sky(paint, ['#0f1424', '#151c33', '#1e2745', '#2b3358', '#463b5f']);
    stars(paint, 46, '#cdd8ff');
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
