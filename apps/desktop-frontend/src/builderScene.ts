import type { Paint } from './pixelScenes';
import { write } from './xeroHostScene';

/** Somebody from XeroHost who builds something block by block over the line of
 * the sidebar. It never lasts. Drawn by code, forever and in another order. */
export const BUILDER_HEIGHT = 46;
const GROUND = BUILDER_HEIGHT - 1;
const BLOCK = 4;
/** Where the blocks are taken from, right after the sign. */
const PILE = 58;

const COLORS: Record<string, readonly [string, string]> = {
  R: ['#e5262b', '#ff6a60'],
  W: ['#d9dde8', '#ffffff'],
  B: ['#3b82d6', '#7db4f2'],
  Y: ['#f5b52e', '#ffe08a'],
  S: ['#6d7488', '#98a0b5'],
  K: ['#343a49', '#525a6d'],
  L: ['#2fbf71', '#a6f5c8'],
  D: ['#8a5a34', '#b07c4c'],
  P: ['#ee8fb5', '#ffc4da'],
};

type End = 'bird' | 'bomb' | 'ball' | 'ship' | 'cat' | 'launch';
interface Plan {
  rows: string[];
  ends: End[];
}
const PLANS: Plan[] = [
  { rows: ['.RR.', 'RRRR', 'WYDW'], ends: ['bird', 'ball', 'cat', 'ship'] },
  { rows: ['KKK', 'KLK', 'KKK', 'KLK'], ends: ['bomb', 'cat', 'ship'] },
  { rows: ['.R.', '.W.', '.B.', 'RWR', 'R.R'], ends: ['launch'] },
  { rows: ['R...R', '.R.R.', '..R..', '.R.R.', 'R...R'], ends: ['ball', 'bomb', 'bird'] },
  { rows: ['..Y..', '..W..', '.PPP.', 'WWWWW'], ends: ['cat', 'bird', 'bomb'] },
  { rows: ['.Y.', '.S.', 'SSS', '.S.', 'SYS'], ends: ['ball', 'ship', 'bomb'] },
];

interface Piece {
  x: number;
  y: number;
  color: string;
  /** Where it goes in the building. */
  tx: number;
  ty: number;
  vx: number;
  vy: number;
  state: 'flying' | 'placed' | 'loose' | 'lifted';
  age: number;
}
interface Bit {
  x: number;
  y: number;
  vx: number;
  vy: number;
  life: number;
  color: string;
}
type Mood = 'fetch' | 'carry' | 'throw' | 'proud' | 'shock' | 'sad';

const overshoot = (from: number, to: number, step: number) => (Math.abs(to - from) <= step ? to : from + Math.sign(to - from) * step);

export class Builder {
  private plan: Plan = PLANS[0]!;
  private last = -1;
  private end: End = 'bird';
  private lastEnd: End | '' = '';
  private todo: { x: number; y: number; color: string }[] = [];
  private total = 0;
  private pieces: Piece[] = [];
  private bits: Bit[] = [];
  private mood: Mood = 'fetch';
  private x = PILE + 14;
  private facing = -1;
  private time = 0;
  private walk = 0;
  private soot = 0;
  private site = 0;
  private broken = false;
  /** The bird, the ball, the ship or the cat. */
  private guest = { x: 0, y: 0 };

  constructor(
    private width: number,
    private random: () => number = Math.random,
  ) {
    this.begin();
  }

  resize(width: number) {
    if (width === this.width) return;
    this.width = width;
    this.pieces = [];
    this.bits = [];
    this.begin();
  }

  private pick<T>(from: readonly T[]): T {
    return from[Math.floor(this.random() * from.length)] as T;
  }

  private begin() {
    let next = Math.floor(this.random() * PLANS.length);
    if (next === this.last) next = (next + 1) % PLANS.length;
    this.last = next;
    this.plan = PLANS[next]!;
    const ends = this.plan.ends.filter((end) => end !== this.lastEnd);
    this.end = this.pick(ends.length ? ends : this.plan.ends);
    this.lastEnd = this.end;
    const { rows } = this.plan;
    const wide = (rows[0]?.length ?? 0) * BLOCK;
    this.site = this.width - wide - 10;
    this.todo = rows
      .flatMap((row, y) => [...row].map((color, x) => ({ color, x: this.site + x * BLOCK, y: GROUND - (rows.length - y) * BLOCK })))
      .filter((one) => one.color !== '.')
      .sort((a, b) => b.y - a.y || a.x - b.x);
    this.total = this.todo.length;
    this.broken = false;
    this.soot = 0;
    this.go('fetch');
  }

  private go(mood: Mood) {
    this.mood = mood;
    this.time = 0;
  }

  private get middle() {
    return this.site + ((this.plan.rows[0]?.length ?? 0) * BLOCK) / 2;
  }
  private get top() {
    return GROUND - this.plan.rows.length * BLOCK;
  }

  private spark(x: number, y: number, count: number, colors: readonly string[], force: number) {
    for (let i = 0; i < count; i++) {
      this.bits.push({
        x,
        y,
        vx: (this.random() - 0.5) * force,
        vy: -this.random() * force * 0.7,
        life: 6 + this.random() * 9,
        color: this.pick(colors),
      });
    }
  }

  /** Everything falls: away from `from`, harder with more force. */
  private smash(from: number, force: number) {
    this.broken = true;
    for (const piece of this.pieces) {
      const away = Math.sign(piece.x + 2 - from) || 1;
      piece.state = 'loose';
      piece.age = 0;
      piece.vx = away * this.random() * force + (this.random() - 0.5) * 0.8;
      piece.vy = -this.random() * force;
    }
    this.spark(this.middle, GROUND - 3, 8, ['#a9b0c2', '#7d8598'], 3);
    this.go('shock');
  }

  tick() {
    this.time++;
    this.move();
    for (const piece of this.pieces) this.fall(piece);
    this.pieces = this.pieces.filter((piece) => !(piece.state === 'loose' && piece.age > 44) && piece.y > -30);
    for (const bit of this.bits) {
      bit.x += bit.vx;
      bit.y += bit.vy;
      bit.vy += 0.18;
      bit.life--;
    }
    this.bits = this.bits.filter((bit) => bit.life > 0 && bit.y < GROUND);
  }

  private fall(piece: Piece) {
    piece.age++;
    if (piece.state === 'flying') {
      const part = Math.min(1, piece.age / 7);
      piece.x = piece.vx + (piece.tx - piece.vx) * part;
      piece.y = piece.vy + (piece.ty - piece.vy) * part - Math.sin(part * Math.PI) * 9;
      if (part === 1) {
        piece.state = 'placed';
        this.spark(piece.tx + 2, piece.ty + BLOCK, 3, ['#c9cfdd', '#8e96a9'], 1.6);
      }
    } else if (piece.state === 'loose') {
      piece.x += piece.vx;
      piece.y += piece.vy;
      piece.vy += 0.42;
      if (piece.y >= GROUND - BLOCK) {
        piece.y = GROUND - BLOCK;
        piece.vy = Math.abs(piece.vy) > 1 ? -piece.vy * 0.4 : 0;
        piece.vx *= 0.6;
      }
    }
  }

  private step(to: number, pace: number): boolean {
    this.facing = to < this.x ? -1 : 1;
    this.x = overshoot(this.x, to, pace);
    this.walk++;
    return this.x === to;
  }

  private move() {
    // Close to the end, he cannot wait to see it.
    const hurry = this.total && this.todo.length < this.total / 3 ? 2.6 : 1.9;
    if (this.mood === 'fetch') {
      if (this.step(PILE + 7, hurry)) this.go('carry');
    } else if (this.mood === 'carry') {
      if (this.time > 3 && this.step(this.site - 14, hurry)) this.go('throw');
    } else if (this.mood === 'throw') {
      if (this.time === 2) {
        const next = this.todo.shift();
        if (next) {
          this.pieces.push({ x: this.x, y: GROUND - 14, color: next.color, tx: next.x, ty: next.y, vx: this.x, vy: GROUND - 14, state: 'flying', age: 0 });
        }
      }
      if (this.time > 5 && this.todo.length) this.go('fetch');
      else if (this.time > 14) {
        this.guest = { x: this.end === 'ball' || this.end === 'bird' || this.end === 'cat' ? this.width + 8 : this.middle, y: -14 };
        this.go('proud');
      }
    } else if (this.mood === 'proud') {
      this.finale();
    } else if (this.mood === 'shock') {
      if (this.soot && this.time % 5 === 0 && this.time < 40) this.spark(this.x + 2, GROUND - 11, 1, ['#8a8f9c'], 1);
      if (this.time > 34) this.go('sad');
    } else if (this.time > 40 && !this.pieces.length) {
      this.begin();
    }
  }

  /** He celebrates for a while, and then it goes wrong. */
  private finale() {
    const t = this.time - 26;
    if (t === -22 || t === -12) this.spark(this.middle, this.top - 2, 7, ['#ffd84a', '#ff6b1a', '#ffffff', '#5ad1ff'], 3.4);
    if (t < 0) return;
    const { guest } = this;
    if (this.end === 'bird') {
      guest.x = overshoot(guest.x, this.middle - 2, 1.6);
      guest.y = guest.x === this.middle - 2 ? overshoot(guest.y, this.top - 3, 1) : Math.max(guest.y, 2) + Math.sin(t / 2) * 0.6;
      // The weight of a small bird is enough.
      if (guest.y === this.top - 3 && t > 60) this.smash(this.middle, 1.5);
    } else if (this.end === 'cat') {
      guest.y = GROUND - 6;
      const beside = this.site + (this.plan.rows[0]?.length ?? 0) * BLOCK + 1;
      guest.x = overshoot(guest.x, beside, 0.7);
      if (guest.x === beside && t > 44) this.smash(beside + 8, 2);
    } else if (this.end === 'ball') {
      guest.x = this.middle + Math.cos(Math.min(t, 24) / 9) * 44;
      if (t > 14) this.smash(this.width, 4.4);
    } else if (this.end === 'bomb') {
      // Something in it was not a block.
      if (t % 6 === 0) this.spark(this.middle, this.top, 2, ['#ffb020', '#fff0a8'], 1.6);
      if (t > 30) {
        this.spark(this.middle, GROUND - 8, 34, ['#ff6b1a', '#ffb020', '#fff0a8', '#5a6070'], 7);
        this.soot = 1;
        this.smash(this.middle, 6);
      }
    } else if (this.end === 'ship') {
      guest.y = overshoot(guest.y, 3, 0.8);
      if (guest.y !== 3) return;
      for (const piece of this.pieces) {
        if (piece.state === 'placed' && this.random() < 0.06) piece.state = 'lifted';
        if (piece.state !== 'lifted') continue;
        piece.y -= 1.3;
        piece.x = overshoot(piece.x, this.middle - 2, 0.4);
        if (piece.y < 5) piece.y = -99;
      }
      if (!this.pieces.length) {
        this.broken = true;
        this.go('shock');
      }
    } else {
      const speed = t < 16 ? 0 : Math.min(3, (t - 16) * 0.12);
      for (const piece of this.pieces) {
        piece.state = 'lifted';
        piece.y -= speed;
      }
      const tail = Math.max(...this.pieces.map((piece) => piece.y), -30) + BLOCK;
      if (tail > -20) this.spark(this.middle, Math.min(tail, GROUND - 1), 4, ['#ff6b1a', '#ffb020', '#fff0a8', '#a9b0c2'], 2.4);
      if (!this.pieces.length) {
        this.broken = true;
        this.go('shock');
      }
    }
  }

  draw(context: CanvasRenderingContext2D) {
    context.clearRect(0, 0, this.width, BUILDER_HEIGHT);
    const paint: Paint = (x, y, w, h, color) => {
      context.fillStyle = color;
      context.fillRect(Math.round(x), Math.round(y), w, h);
    };
    const block = (x: number, y: number, name: string) => {
      const [body, light] = COLORS[name] ?? COLORS.S!;
      paint(x, y, BLOCK, BLOCK, body);
      paint(x, y, BLOCK - 1, 1, light);
      paint(x, y, 1, BLOCK - 1, light);
    };
    this.sign(paint);
    if (this.mood !== 'proud' || this.end !== 'ship' || this.guest.y !== 3) this.outline(paint);
    // The pile goes down as the building goes up.
    const left = Math.min(this.todo.length, 6);
    const spots = [[0, 1], [4, 1], [2, 2], [-4, 1], [-2, 2], [0, 3]] as const;
    for (let i = left - 1; i >= 0; i--) block(PILE + spots[i]![0], GROUND - spots[i]![1] * BLOCK, this.todo[i]?.color ?? 'S');
    if (this.mood === 'proud') this.behind(paint);
    for (const piece of this.pieces) if (piece.state !== 'loose' || piece.age < 30 || piece.age % 4 < 2) block(piece.x, piece.y, piece.color);
    if (this.mood === 'proud' || (this.mood === 'shock' && this.time < 26)) this.visitor(paint);
    this.person(paint, block);
    for (const bit of this.bits) paint(bit.x, bit.y, 1, 1, bit.color);
  }

  private sign(paint: Paint) {
    paint(8, GROUND - 6, 2, 6, '#7a4d2b');
    paint(41, GROUND - 6, 2, 6, '#7a4d2b');
    paint(0, GROUND - 19, 51, 13, '#8a5a34');
    paint(1, GROUND - 18, 49, 11, '#1b1d25');
    write(paint, 'Host', write(paint, 'Xero', 3, GROUND - 16, '#ffffff'), GROUND - 16, '#ff3b33');
  }

  /** Marks on the ground of what is coming. */
  private outline(paint: Paint) {
    if (this.broken) return;
    const wide = (this.plan.rows[0]?.length ?? 0) * BLOCK;
    paint(this.site - 3, GROUND - 3, 1, 3, '#f5b52e');
    paint(this.site + wide + 2, GROUND - 3, 1, 3, '#f5b52e');
  }

  private behind(paint: Paint) {
    if (this.end === 'ship' && this.guest.y === 3 && this.time % 4 < 3) {
      for (let y = 7; y < GROUND; y += 2) {
        const half = 3 + ((y - 7) * 9) / GROUND;
        paint(this.middle - half, y, half * 2, 1, '#8ff0c8');
      }
    }
  }

  private visitor(paint: Paint) {
    const { x, y } = this.guest;
    const flap = this.time % 4 < 2;
    const gone = this.mood === 'shock';
    if (this.time < 26 && !gone) return;
    if (this.end === 'bird') {
      const top = gone ? y - this.time : y;
      const left = gone ? x - this.time : x;
      paint(left, top, 4, 2, '#4a9fdc');
      paint(left - 1, top, 1, 1, '#f5b52e');
      paint(left + 4, top - (flap ? 1 : 0), 1, 1, '#4a9fdc');
      if (flap || (!gone && y !== this.top - 3)) paint(left + 1, top - 1, 2, 1, '#8cc6ee');
    } else if (this.end === 'cat') {
      const left = gone ? x + this.time * 1.4 : x;
      const legs = flap ? 0 : 1;
      paint(left + 1, y + 1, 7, 3, '#e58a3a');
      paint(left + 3, y + 1, 1, 3, '#b9642a');
      paint(left + 5, y + 1, 1, 3, '#b9642a');
      const head = gone ? left + 7 : left - 1;
      paint(head, y - 1, 4, 3, '#f0a052');
      paint(head, y - 2, 1, 1, '#e58a3a');
      paint(head + 3, y - 2, 1, 1, '#e58a3a');
      paint(head + 1, y, 1, 1, '#22252e');
      paint(gone ? left : left + 8, y - 2, 1, 4, '#e58a3a');
      paint(left + 1 + legs, y + 4, 1, 2, '#b9642a');
      paint(left + 6 - legs, y + 4, 1, 2, '#b9642a');
      // One paw is all it takes.
      if (!gone && this.time > 62) paint(left - 3, y + 2 - (flap ? 1 : 0), 4, 1, '#f0a052');
    } else if (this.end === 'ball') {
      const swing = gone ? Math.max(this.middle - 6 - this.time * 0.5, this.middle - 14) : x;
      const hang = GROUND - 14 - Math.abs(swing - this.middle) / 5;
      for (let i = 0; i < hang; i += 2) paint(this.middle + ((swing - this.middle) * i) / hang, i, 1, 1, '#98a0b5');
      paint(swing - 3, hang, 8, 6, '#454c5e');
      paint(swing - 2, hang - 1, 6, 8, '#454c5e');
      paint(swing - 1, hang + 1, 2, 2, '#8c94a8');
    } else if (this.end === 'ship') {
      const top = gone ? 3 - this.time : y;
      const left = this.middle + (gone ? this.time * 1.5 : 0);
      paint(left - 3, top - 2, 6, 2, '#a6e8ff');
      paint(left - 8, top, 16, 2, '#98a0b5');
      paint(left - 6, top + 2, 12, 1, '#6d7488');
      for (const light of [-6, -1, 4]) paint(left + light, top + 1, 2, 1, flap ? '#ff5a4d' : '#ffe08a');
    }
  }

  private person(paint: Paint, block: (x: number, y: number, name: string) => void) {
    const { mood, time } = this;
    const moving = mood === 'fetch' || (mood === 'carry' && time > 3);
    const jump = mood === 'proud' && time < 26 ? Math.abs(Math.sin(time / 2.2)) * 5 : 0;
    const start = mood === 'shock' && time < 5 ? 3 : 0;
    const sits = mood === 'sad';
    const x = this.x;
    const y = GROUND - 11 - jump - start + (sits ? 2 : 0) - (moving && this.walk % 4 < 2 ? 1 : 0);
    const dirty = this.soot > 0 && (mood === 'shock' || sits);
    const skin = dirty ? '#3a3d47' : '#e8b088';
    const shirt = dirty ? '#2b2e37' : '#e5262b';
    const ahead = this.facing > 0 || mood === 'proud' || mood === 'shock' || sits;
    // Helmet
    paint(x, y, 5, 2, dirty ? '#6e5a2a' : '#f5b52e');
    paint(ahead ? x : x - 1, y + 2, 6, 1, dirty ? '#594820' : '#d9961c');
    paint(x, y + 3, 5, 3, skin);
    const eye = dirty ? '#ffffff' : '#22252e';
    if (mood === 'shock') {
      paint(x + 1, y + 3, 1, 2, eye);
      paint(x + 4, y + 3, 1, 2, eye);
    } else if (!sits) paint(ahead ? x + 4 : x, y + 4, 1, 1, eye);
    paint(x, y + 6, 5, sits ? 2 : 3, shirt);
    const holding = mood === 'carry' || (mood === 'throw' && time < 2);
    if (holding || jump || (mood === 'throw' && time < 5) || (mood === 'proud' && time < 26)) {
      paint(x - 1, y + 3, 1, 4, skin);
      paint(x + 5, y + 3, 1, 4, skin);
    } else if (mood === 'shock') {
      paint(x - 1, y + 4, 1, 2, skin);
      paint(x + 5, y + 4, 1, 2, skin);
    } else {
      paint(x - 1, y + 6, 1, 2, skin);
      paint(x + 5, y + 6, 1, 2, skin);
    }
    if (holding && this.todo[0]) block(x + 0.5, y - BLOCK, this.todo[0].color);
    const legs = '#2f4a86';
    if (sits) paint(x, y + 8, 7, 1, legs);
    else {
      const open = moving && this.walk % 4 < 2;
      paint(open ? x - 1 : x + 1, y + 9, 1, 2, legs);
      paint(open ? x + 5 : x + 3, y + 9, 1, 2, legs);
    }
    // What he thinks of it.
    if (mood === 'shock' && time > 3) {
      paint(x + 2, y - 8, 2, 4, '#ff5a4d');
      paint(x + 2, y - 3, 2, 1, '#ff5a4d');
    }
    if (sits && time > 8) for (let i = 0; i < Math.min(3, Math.floor((time - 4) / 5)); i++) paint(x + i * 3 - 1, y - 4, 2, 1, '#98a0b5');
  }

  /** For who prefers no movement: finished, for once. */
  still() {
    this.plan = PLANS[3]!;
    this.broken = false;
    this.site = this.width - 30;
    this.todo = [];
    this.bits = [];
    this.pieces = this.plan.rows.flatMap((row, y) =>
      [...row].flatMap((color, x) => (color === '.' ? [] : [{ x: this.site + x * BLOCK, y: GROUND - (5 - y) * BLOCK, color, tx: 0, ty: 0, vx: 0, vy: 0, state: 'placed' as const, age: 0 }])),
    );
    this.x = this.site - 14;
    this.facing = 1;
    this.go('fetch');
    this.walk = 2;
  }
}
