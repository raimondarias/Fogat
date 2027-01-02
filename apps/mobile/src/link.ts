/**
 * The connection with the PC. Everything goes encrypted end to end, with the
 * same code the PC runs; the relay in the middle only moves bytes.
 */
import { reactive } from 'vue';

import { app, askOpened, bridge, HERE, inside, native, onOpened } from './here';
import { t } from './i18n';
import { dropNotices } from './registration';
import { goHome } from './route';
import { dial, type Socket } from './socket';
import * as store from './store';
import init, { Channel, new_key, Pair, read_invite } from './wasm/fogat';

export type Role = 'view' | 'moderate' | 'admin';
/** What somebody else's PC can let a guest do in one server. */
export type Permission = 'power' | 'console' | 'command' | 'players' | 'files' | 'content' | 'worlds' | 'backups' | 'settings';
export interface Grant {
  server: number;
  may: Permission[];
  /** Seconds since 1970. */
  until: number | null;
}
export interface Server {
  id: number;
  name: string;
  kind: string;
  version: string;
  installed: boolean;
  eula: boolean;
  running: boolean;
  ready: boolean;
  busy: boolean;
  players: string[];
  maxPlayers: number | null;
  startedAt: number | null;
  crashedAt: number | null;
  address: string | null;
  cpu: number | null;
  memoryMb: number | null;
  memoryLimitMb: number | null;
  /** What the PC is downloading for it, in English. An older Fogat does not say either. */
  progress?: string | null;
  /** Why it could not be installed or started. */
  problem?: string | null;
}
export interface Player {
  name: string;
  online: boolean;
  op: boolean;
  whitelisted: boolean;
  banned: boolean;
  lastSeen: number | null;
  playedMinutes: number | null;
}
export interface Backup {
  fileName: string;
  kind: string;
  sizeBytes: number;
  createdAt: string;
  /** An older Fogat does not say it. */
  locked?: boolean;
}
export interface Line {
  seq: number;
  run: number;
  text: string;
  /** The same with the server's colours. An older Fogat does not say it. */
  styled?: string;
}
export interface Usage {
  at: number;
  cpu: number;
  memoryMb: number;
}
export interface NoticeInfo {
  kind: 'crashed' | 'restarting' | 'gaveUp' | 'lowMemory';
  server: string;
}
export type Preset = 'none' | 'g1' | 'zgc' | 'memory' | 'shared' | 'mods' | 'modpack' | 'players' | 'worldgen' | 'custom';
export interface Startup {
  ramMb: number;
  preset: Preset;
  cpuCores: number | null;
  reserveRam: boolean;
  autoStart: boolean;
  restartOnCrash: boolean;
  /** Minutes without players; 0 is never. */
  sleepAfter: number;
}
export interface StartupInfo extends Startup {
  hasCustom: boolean;
  totalMb: number | null;
  cores: number | null;
}
export type RuleValue = boolean | number;
export interface GameRules {
  world: string;
  created: boolean;
  rules: { id: string; value: RuleValue }[];
}
export type TaskAction = 'restart' | 'start' | 'stop' | 'backup' | 'command';
export interface Plan {
  action: TaskAction;
  when: { type: 'daily'; minute: number; days: number[] } | { type: 'every'; minutes: number };
  command: string;
  warning: string;
  enabled: boolean;
}
export interface Task {
  id: number;
  plan: Plan;
  since: number;
  lastRun: number | null;
  lastError: string | null;
}
export interface Installed {
  fileName: string;
  projectId: string | null;
  versionId: string | null;
  title: string | null;
  sizeBytes: number;
  enabled: boolean;
}
export interface Content {
  installed: Installed[];
  icons: Record<string, string>;
}
export interface ContentUpdate {
  fileName: string;
  versionNumber: string;
}
export type ContentKind = 'mod' | 'datapack';
export interface Project {
  projectId: string;
  title: string;
  description: string;
  iconUrl: string | null;
  downloads: number;
  author: string;
}
export interface SearchPage {
  hits: Project[];
  total: number;
}
export interface Version {
  id: string;
  versionNumber: string;
  versionType: string;
  gameVersions: string[];
  datePublished: string | null;
}
export interface Versions {
  /** The server's Minecraft version. */
  game: string;
  versions: Version[];
}
export interface World {
  name: string;
  active: boolean;
  sizeBytes: number;
  modified: number | null;
  version: string | null;
}
export interface Datapack {
  fileName: string;
  sizeBytes: number;
  valid: boolean;
  title: string | null;
  projectId: string | null;
}
export interface FileEntry {
  name: string;
  isDir: boolean;
  sizeBytes: number;
  modified: number | null;
  /** `name`: it is only opened on the PC. */
  reach: 'name' | 'read' | 'write';
  removable: boolean;
}
export interface Folder {
  entries: FileEntry[];
  /** Counting the ones that do not fit. */
  total: number;
}
export interface TextFile {
  text: string;
  revision: string;
  editable: boolean;
}
export interface Item {
  slot: number;
  id: string;
  count: number;
  name?: string;
  enchantments?: { id: string; level: number }[];
  damage?: number;
  maxDamage?: number;
  contents?: Item[];
}
export type Worn = 'head' | 'chest' | 'legs' | 'feet' | 'offhand';
export type ItemPlace = 'inventory' | 'ender' | Worn;
export interface PlayerState {
  savedAt: number | null;
  health: number;
  food: number;
  level: number;
  gameMode: string | null;
  dimension: string | null;
  inventory: Item[];
  equipment: Record<Worn, Item | null>;
  enderChest: Item[];
}
export interface Looks {
  names: Record<string, string>;
  icons: Record<string, string>;
  enchantments: Record<string, string>;
}
export interface Creating {
  kinds: string[];
  bedrockProblem: string | null;
  totalMb: number | null;
  suggestedMb: number | null;
  /** Whether it can install Geyser with a new server. An older Fogat does not say it. */
  crossplay?: boolean;
  /** What this phone has to get from a PC before it can have a Horizon server. */
  gameFiles?: string | null;
}
export type Deed = 'message' | 'kick' | 'ban' | 'pardon' | 'allow' | 'disallow' | 'op' | 'deop';
export type Request =
  | { do: 'servers' | 'leaveConsole' }
  | { do: 'usage' | 'players' | 'backups' | 'console' | 'createBackup' | 'properties' | 'gamerules' | 'startup' | 'tasks'; server: number }
  | { do: 'power'; server: number; action: 'start' | 'stop' | 'restart' | 'kill' }
  | { do: 'player'; server: number; action: Deed; name: string; text?: string }
  | { do: 'command'; server: number; text: string }
  | { do: 'restoreBackup' | 'deleteBackup'; server: number; file: string }
  | { do: 'lockBackup'; server: number; file: string; locked: boolean }
  | { do: 'whitelist'; server: number; on: boolean }
  | { do: 'saveProperties'; server: number; changes: Record<string, string> }
  | { do: 'saveGamerules'; server: number; changes: Record<string, RuleValue> }
  | { do: 'saveStartup'; server: number; startup: Startup & { sleepTexts: [string, string, string] | null } }
  | { do: 'saveTask'; server: number; id: number | null; plan: Plan }
  | { do: 'deleteTask' | 'runTask'; server: number; id: number }
  | { do: 'content' | 'contentUpdates' | 'worlds'; server: number }
  | { do: 'search'; server: number; kind: ContentKind; query: string; offset: number }
  | { do: 'versions'; server: number; kind: ContentKind; project: string }
  | { do: 'install'; server: number; project: string; version: string | null }
  | { do: 'updateContent'; server: number; files: string[] }
  | { do: 'enableContent'; server: number; file: string; on: boolean }
  | { do: 'removeContent'; server: number; file: string }
  | { do: 'useWorld' | 'deleteWorld' | 'datapacks'; server: number; world: string }
  | { do: 'installDatapack'; server: number; world: string; project: string; version: string }
  | { do: 'removeDatapack'; server: number; world: string; file: string }
  | { do: 'files'; server: number; folder: string }
  | { do: 'readFile' | 'deleteFile'; server: number; path: string }
  | { do: 'writeFile'; server: number; path: string; text: string; revision: string }
  | { do: 'createFile'; server: number; folder: string; name: string; isFolder: boolean }
  | { do: 'renameFile'; server: number; path: string; name: string }
  | { do: 'inventory'; server: number; name: string }
  | { do: 'looks'; server: number; items: string[]; enchantments: string[] }
  | { do: 'takeItem'; server: number; name: string; place: ItemPlace; slot: number; item: string }
  | { do: 'creating' }
  | { do: 'manage'; room: string; key: string }
  | { do: 'gameVersions'; kind: string }
  | { do: 'gameFiles'; name: string; at: number }
  | { do: 'createServer'; name: string; kind: string; version: string; ramMb: number; eula: boolean; geyser?: true }
  | { do: 'installServer'; server: number; eula: boolean }
  | { do: 'acceptEula'; server: number }
  | { do: 'notices'; to: { endpoint: string; p256dh: string; auth: string } | null };

type Down =
  | { type: 'waiting' | 'refused' | 'removed' | 'pong' }
  | { type: 'welcome'; role: Role; pc: string; pushKey: string; features?: number; guest?: Grant[] }
  | { type: 'access'; guest: Grant[] }
  | { type: 'role'; role: Role }
  | { type: 'answer'; id: number; ok: boolean; value: unknown }
  | { type: 'servers'; servers: Server[] }
  | { type: 'console'; server: number; lines: Line[] }
  | { type: 'notice'; notice: NoticeInfo };

/** Why pairing did not work. */
export type PairProblem = 'link' | 'code' | 'refused' | 'pcOff' | 'network';
/** And why a shared server could not be entered. */
export type GuestProblem = PairProblem | 'gone';
export type Phase =
  | 'starting'
  | 'unpaired'
  | 'connecting'
  /** The relay answers, but the PC is not there. */
  | 'pcOff'
  | 'noNetwork'
  | 'online';

export interface Pc {
  room: string;
  name: string;
  /** The name it has without the one given here. */
  own: string;
  guest: boolean;
  /** It can handle the servers of this phone. */
  back: boolean;
}

export const link = reactive({
  phase: 'starting' as Phase,
  /** Every PC this phone can control. The rest of this is about the one on screen. */
  pcs: [] as Pc[],
  room: '',
  role: 'view' as Role,
  pc: '',
  pushKey: '',
  /** What that Fogat lets a phone do: see `FEATURES` in `fogat-remote`. */
  features: 0,
  /** Only in somebody else's PC: what can be done in each of the servers they share. */
  guest: null as Grant[] | null,
  servers: null as Server[] | null,
  /** The PC that took this phone's permission away. */
  removed: '',
  /** It was somebody else's. */
  removedGuest: false,
  /** The person has not said yet whether this PC can handle the servers of this phone. */
  offering: false,
});

const RANK: Record<Role, number> = { view: 0, moderate: 1, admin: 2 };
/** Only decides what is shown: the PC checks every request by itself. */
export const can = (role: Role): boolean => RANK[link.role] >= RANK[role];

/** Which phones have each one. */
const PHONES: Record<Permission, Role> = {
  power: 'moderate',
  console: 'moderate',
  players: 'moderate',
  command: 'admin',
  files: 'admin',
  content: 'admin',
  worlds: 'admin',
  backups: 'admin',
  settings: 'admin',
};
/** The same for one server, whether it is a phone of the PC or a guest. */
export function may(server: number, ...what: Permission[]): boolean {
  if (!link.guest) return what.every((one) => can(PHONES[one]));
  const grant = link.guest.find((one) => one.server === server);
  return !!grant && what.every((one) => grant.may.includes(one));
}

export class Refused extends Error {}
export const LOST = 'lost';

const notices = new Set<(notice: NoticeInfo) => void>();
const consoles = new Set<(server: number, lines: Line[]) => void>();
const welcomes = new Set<() => void>();
const on = <T>(all: Set<T>) => (what: T) => {
  all.add(what);
  return () => void all.delete(what);
};
export const onNotice = on(notices);
export const onConsole = on(consoles);
/** Each time the connection is back, also when it was already on screen. */
export const onWelcome = on(welcomes);

const SILENCE = 45_000;
const PING = 15_000;

/** A guest whose device the PC does not know yet says who they are. */
type Greeting = { type: 'hello' } | { type: 'guest'; badge: string; link?: string };

type Why = 'pcOff' | 'network' | 'answer' | 'end';
type Sent = { type: 'ping' } | { type: 'ask'; id: number; request: Request };
/** A conversation with whoever has the servers. */
interface Talk {
  /** Whether it could be sent. */
  send(what: Sent): boolean;
  end(): void;
}

class Line_ implements Talk {
  private channel: Channel;
  private greeted = false;
  private heard = Date.now();
  private timer: ReturnType<typeof setInterval>;
  number = '';

  constructor(
    private socket: Socket,
    room: string,
    keys: { mine: Uint8Array; pc: Uint8Array; code?: Uint8Array; name: string },
    private greeting: Greeting,
    private events: { number?: (text: string) => void; message: (what: Down) => void; closed: (why: Why) => void },
  ) {
    this.channel = new Channel(keys.mine, keys.pc, room, keys.code, keys.name);
    socket.binaryType = 'arraybuffer';
    socket.onopen = () => socket.send(room);
    socket.onmessage = ({ data }) => this.receive(data as string | ArrayBuffer);
    socket.onclose = socket.onerror = () => this.end();
    this.timer = setInterval(() => {
      if (Date.now() - this.heard > SILENCE) this.end();
      else if (this.greeted) this.send({ type: 'ping' });
    }, PING);
  }

  private why: Why = 'network';
  private ended = false;

  end() {
    if (this.ended) return;
    this.ended = true;
    clearInterval(this.timer);
    this.socket.onclose = this.socket.onerror = this.socket.onmessage = null;
    this.socket.close();
    this.channel.free();
    this.events.closed(this.why);
  }

  private receive(data: string | ArrayBuffer) {
    this.heard = Date.now();
    try {
      if (typeof data === 'string') {
        if (data === 'open') {
          this.why = 'answer';
          this.socket.send(this.channel.first() as BufferSource);
        } else {
          this.why = 'pcOff';
          this.end();
        }
      } else if (!this.greeted) {
        this.number = this.channel.finish(new Uint8Array(data));
        this.greeted = true;
        this.why = 'end';
        this.events.number?.(this.number);
        this.send(this.greeting);
      } else {
        const text = this.channel.open(new Uint8Array(data));
        if (text !== undefined) this.events.message(JSON.parse(text) as Down);
      }
    } catch {
      // Something changed on the way: nothing from here is to be trusted.
      this.end();
    }
  }

  send(what: Greeting | Sent) {
    if (this.ended || this.socket.readyState !== WebSocket.OPEN) return false;
    for (const piece of this.channel.seal(JSON.stringify(what))) {
      this.socket.send(piece.bytes() as BufferSource);
      piece.free();
    }
    return true;
  }
}

/** Like `Line_`, with the servers of this same phone: nothing leaves it. */
class Inside implements Talk {
  private ended = false;
  private stop?: () => void;

  constructor(private events: { message: (what: Down) => void; closed: (why: Why) => void }) {
    void this.open();
  }

  private async open() {
    try {
      this.stop = await bridge!.event.listen<Down>('here', ({ payload }) => !this.ended && this.events.message(payload));
      if (this.ended) return this.stop();
      const welcome = await native<Down>('here_open');
      if (!this.ended) this.events.message(welcome);
    } catch {
      this.end();
    }
  }

  end() {
    if (this.ended) return;
    this.ended = true;
    this.stop?.();
    this.events.closed('end');
  }

  send(what: Sent) {
    if (this.ended) return false;
    if (what.type !== 'ask') return true;
    const answer = (ok: boolean) => (value: unknown) => !this.ended && this.events.message({ type: 'answer', id: what.id, ok, value });
    native<unknown>('here_ask', { request: what.request }).then(answer(true), answer(false));
    return true;
  }
}

/** This phone, as one more in the list. It has no key: nothing travels. */
const PHONE: store.Link = { room: HERE, pc: new Uint8Array(), pcName: '', sealed: new ArrayBuffer(0), iv: new Uint8Array() };

let saved: store.Link | undefined;
let line: Talk | null = null;
let next = 1;
let wait = 1000;
let retry: ReturnType<typeof setTimeout> | undefined;
const asked = new Map<number, { resolve: (value: unknown) => void; reject: (error: Error) => void }>();

function dropAsked() {
  for (const { reject } of asked.values()) reject(new Refused(LOST));
  asked.clear();
}

const names = (all: store.Link[]) => (link.pcs = all.map((one) => ({ room: one.room, name: store.nameOf(one), own: one.pcName, guest: !!one.guest, back: !!one.back })));
const keep = async (one: store.Link) => names(await store.keepLink(one));

/** Gives a PC another name on this phone only. Without one it goes back to its own. */
export async function rename(room: string, name: string) {
  const one = saved?.room === room ? saved : (await store.links()).all.find((l) => l.room === room);
  if (!one) return;
  const given = name.trim();
  const alias = given === one.pcName ? '' : given;
  await keep({ ...one, alias });
  one.alias = alias;
  if (link.room === room) link.pc = store.nameOf(one);
}

/** What a PC has to know to handle the servers of a phone. */
const HANDLES = 6;
/** The PC on screen could handle the servers of this phone, if the person wants. */
export const canManageBack = (): boolean => app && !inside.value && !link.guest && link.phase === 'online' && link.features >= HANDLES;

async function keepBack(room: string, back: string) {
  const one = saved?.room === room ? saved : (await store.links()).all.find((l) => l.room === room);
  if (!one) return;
  one.back = back;
  await keep({ ...one });
  if (link.room === room) link.offering = false;
}

/** Lets the PC on screen handle the servers of this phone. Each one tells the other who it is through what is already encrypted between both. */
export async function allowPc(): Promise<void> {
  const room = link.room;
  const here = await native<{ room: string; key: string }>('here_place');
  const pc = (await ask({ do: 'manage', ...here })) as { key: string; name: string };
  await native('here_allow', { key: pc.key, name: pc.name });
  await keepBack(room, pc.key);
}
export const declinePc = (): Promise<void> => keepBack(link.room, '');

/** That PC no longer handles them, from this moment. */
export async function stopPc(room: string): Promise<void> {
  const one = (await store.links()).all.find((l) => l.room === room);
  if (one?.back) await native('here_disallow', { key: one.back });
  await keepBack(room, '');
}

/** Lets go of the PC on screen without a word to whoever was listening to it. */
function letGo() {
  clearTimeout(retry);
  const old = line;
  line = null;
  old?.end();
  dropAsked();
}

/** Puts a PC on screen. What was there belonged to another one. */
function show(one: store.Link | undefined) {
  // In the app there is always this phone.
  if (!one && app) one = PHONE;
  saved = one;
  inside.value = one === PHONE;
  goHome();
  Object.assign(link, { room: one?.room ?? '', pc: one ? store.nameOf(one) : '', servers: null, role: 'view', guest: one?.guest ? [] : null, pushKey: '', features: 0, offering: false, phase: one ? 'connecting' : 'unpaired' });
  if (one) void store.write('current', one.room);
}

/** Changes to another PC. */
export async function choose(room: string) {
  if (saved?.room === room) return;
  const one = app && room === HERE ? PHONE : (await store.links()).all.find((l) => l.room === room);
  if (!one) return;
  letGo();
  show(one);
  reconnect();
}

/** Whether a PC is there now, without opening a session with it. */
export function isThere(room: string): Promise<boolean | null> {
  return new Promise((resolve) => {
    const socket = dial();
    const tell = (there: boolean | null) => {
      clearTimeout(limit);
      socket.onclose = socket.onerror = socket.onmessage = null;
      socket.close();
      resolve(there);
    };
    const limit = setTimeout(() => tell(null), 8000);
    socket.onopen = () => socket.send(room);
    socket.onmessage = ({ data }) => tell(data === 'open');
    socket.onclose = socket.onerror = () => tell(null);
  });
}

function hear(what: Down) {
  if (what.type === 'welcome') {
    wait = 1000;
    // A guest is not told the name of the PC.
    const pc = saved?.alias || what.pc || link.pc;
    Object.assign(link, { phase: 'online', role: what.role, guest: what.guest ?? null, pc, pushKey: what.pushKey, features: what.features ?? 0 });
    link.offering = canManageBack() && saved?.back === undefined;
    if (saved && !inside.value && !what.guest && saved.pcName !== what.pc) {
      saved.pcName = what.pc;
      void keep(saved);
    }
    void ask({ do: 'servers' }).then((servers) => (link.servers = servers as Server[]), () => undefined);
    for (const tell of welcomes) tell();
  } else if (what.type === 'removed') {
    [link.removed, link.removedGuest] = [link.pc, !!saved?.guest];
    void unpair();
  } else if (what.type === 'role') link.role = what.role;
  else if (what.type === 'access') link.guest = what.guest;
  else if (what.type === 'servers') link.servers = what.servers;
  else if (what.type === 'console') for (const tell of consoles) tell(what.server, what.lines);
  else if (what.type === 'notice') for (const tell of notices) tell(what.notice);
  else if (what.type === 'answer') {
    const { resolve, reject } = asked.get(what.id) ?? {};
    asked.delete(what.id);
    if (what.ok) resolve?.(what.value);
    else reject?.(new Refused(String(what.value)));
  }
}

async function connect() {
  clearTimeout(retry);
  if (!saved || line || document.hidden) return;
  const to = saved;
  const mine = to === PHONE ? null : await store.openKey(to);
  if (saved !== to || line) return;
  if (link.phase === 'starting' || link.phase === 'online') link.phase = 'connecting';
  const events = {
    message: hear,
    closed: (why: Why) => {
      if (line !== talking) return;
      line = null;
      dropAsked();
      if (!saved) return;
      link.phase = document.hidden ? 'connecting' : why === 'pcOff' ? 'pcOff' : why === 'network' ? 'noNetwork' : 'connecting';
      if (document.hidden) return;
      retry = setTimeout(() => void connect(), wait);
      wait = Math.min(wait * 2, 15_000);
    },
  };
  const talking: Talk = mine ? new Line_(dial(), to.room, { mine, pc: to.pc, name: '' }, { type: 'hello' }, events) : new Inside(events);
  line = talking;
}

export function reconnect() {
  wait = 1000;
  void connect();
}

/** Asks the PC for something. Rejects with a text to show. */
export function ask(request: Request): Promise<unknown> {
  return new Promise((resolve, reject) => {
    const id = next++ >>> 0;
    if (!line || link.phase !== 'online' || !line.send({ type: 'ask', id, request })) {
      reject(new Refused(LOST));
      return;
    }
    asked.set(id, { resolve, reject });
  });
}

export async function start() {
  // Out of sight it lets go: the PC then uses notices, and the battery lasts.
  document.addEventListener('visibilitychange', () => {
    if (document.hidden) line?.end();
    else reconnect();
  });
  await init();
  const { all, current } = await store.links();
  names(all);
  // Opened from a notice: its PC goes first.
  const asked = roomInAddress();
  saved = all.find((one) => one.room === asked) ?? (app && current === HERE ? PHONE : all.find((one) => one.room === current)) ?? all[0] ?? (app ? PHONE : undefined);
  inside.value = saved === PHONE;
  if (saved) {
    if (saved.room !== current) show(saved);
    Object.assign(link, { room: saved.room, pc: store.nameOf(saved), guest: saved.guest ? [] : null, phase: 'connecting' });
    void connect();
  } else link.phase = 'unpaired';
  // A notice touched with the app open.
  navigator.serviceWorker?.addEventListener('message', ({ data }) => {
    if (typeof data?.room === 'string') void choose(data.room);
  });
  onOpened((address) => {
    const room = PLACE.exec(address)?.[1];
    if (room) void choose(room);
  });
  void askOpened();
  addEventListener('online', reconnect);
}

/** Where a notice leads. */
const PLACE = /#pc=([\w-]+)$/;
function roomInAddress(): string | undefined {
  const room = PLACE.exec(location.hash)?.[1];
  if (room) history.replaceState(history.state, '', location.pathname);
  return room;
}

export function isInvite(text: string): boolean {
  const invite = read_invite(text);
  invite?.free();
  return invite !== undefined;
}

/** Pairs with the PC of a QR, next to those already there. `number` arrives to compare it with the PC's. */
export async function pair(text: string, name: string, number: (text: string) => void): Promise<void> {
  const invite = read_invite(text);
  if (!invite) throw new Error('link' satisfies PairProblem);
  const { room, pc, code } = invite;
  invite.free();
  // The same PC again: with its same key it does not appear there twice.
  const known = (await store.links()).all.find((one) => one.room === room);
  const mine = known ? await store.openKey(known) : new_key();
  await introduce({ room, pc, code, name }, mine, { type: 'hello' }, number);
}

export const text64 = (bytes: Uint8Array): string => btoa(String.fromCharCode(...bytes)).replaceAll('+', '-').replaceAll('/', '_').replaceAll('=', '');

export interface Host {
  room: string;
  pc: Uint8Array;
  /** Whoever shares it. */
  name: string;
  /** Who is signed in here. */
  person: string;
  /** The end of the link that invited them. With it nobody has to accept. */
  link?: string;
}
/** Enters somebody else's PC for the first time from this device, or with one more invitation. `number` arrives when its owner has to accept it. */
export async function enter(host: Host, device: string, badge: (key: string) => Promise<string>, number: (text: string) => void, stop: AbortSignal): Promise<void> {
  const known = (await store.links()).all.find((one) => one.room === host.room && one.guest === host.person);
  let mine: Uint8Array;
  let key = known?.key;
  if (known && key) mine = await store.openKey(known);
  else {
    const made = new Pair();
    [mine, key] = [made.private, text64(made.public)];
    made.free();
  }
  await introduce({ room: host.room, pc: host.pc, name: device, host, key }, mine, { type: 'guest', badge: await badge(key), ...(host.link ? { link: host.link } : {}) }, number, stop);
}

/** The first conversation with a PC, which ends when the person there accepts. */
function introduce(
  { room, pc, code, name, host, key }: { room: string; pc: Uint8Array; code?: Uint8Array; name: string; host?: Host; key?: string },
  mine: Uint8Array,
  greeting: Greeting,
  number: (text: string) => void,
  stop?: AbortSignal,
): Promise<void> {
  return new Promise<void>((resolve, reject) => {
    const fail = (why: GuestProblem) => reject(new Error(why));
    let done = false;
    const talking = new Line_(dial(), room, { mine, pc, code, name }, greeting, {
      number: host ? undefined : number,
      message: async (what) => {
        if (what.type === 'refused') {
          fail('refused');
          talking.end();
        } else if (what.type === 'removed' && !done) {
          fail('gone');
          talking.end();
        } else if (what.type === 'waiting' && host) {
          number(talking.number);
        } else if (what.type === 'welcome') {
          done = true;
          // Paired again, it keeps the name it had here.
          const alias = (await store.links()).all.find((one) => one.room === room)?.alias;
          const made = await store.saveLink({ room, pc, pcName: host?.name ?? what.pc, alias, guest: host?.person, key }, mine);
          await keep(made);
          letGo();
          show(made);
          link.removed = '';
          line = talking;
          hear(what);
          resolve();
        } else if (done) hear(what);
      },
      closed: (why) => {
        if (!done) fail(why === 'pcOff' ? 'pcOff' : why === 'network' ? 'network' : why === 'answer' ? (host ? 'gone' : 'code') : 'refused');
        else if (line === talking) {
          line = null;
          dropAsked();
          link.phase = 'connecting';
          reconnect();
        }
      },
    });
    stop?.addEventListener('abort', () => done || talking.end());
  });
}

/** Forgets the PC on screen. The person at the PC can also remove the phone there. */
export const unpair = (): Promise<void> => (saved ? forget(saved.room) : Promise.resolve());

export async function forget(room: string) {
  const here = saved?.room === room;
  // It works in both directions or in none.
  const back = app && (await store.links()).all.find((one) => one.room === room)?.back;
  if (back) await native('here_disallow', { key: back });
  if (here) {
    saved = undefined;
    letGo();
  }
  const rest = await store.forget(room);
  names(rest);
  if (here) {
    show(rest[0]);
    if (saved) reconnect();
  }
  await dropNotices(room);
}

/** Before Fogat could change things with the server on, it had to be off. */
export const mustStop = (server: Server): boolean => server.running && link.features < 4;

/** What a PC has to know to lend the files of the game. */
const LENDS = 5;
/** Milliseconds between two pieces: a PC hangs up on whoever asks more than 60 times in 10 seconds. */
const PACE = 200;
/** Takes the files of the game from a PC, which stays out of the screen. Tells how much has come, from 0 to 1. */
export async function takeGameFiles(room: string, name: string, tell: (done: number) => void): Promise<void> {
  const from = (await store.links()).all.find((one) => one.room === room);
  if (!from) throw new Refused(LOST);
  const mine = await store.openKey(from);
  let answer: ((what: Down) => void) | undefined;
  let fail: (error: Error) => void = () => undefined;
  const hearing = (wanted: Down['type']) =>
    new Promise<Down>((resolve, reject) => {
      fail = reject;
      answer = (what) => {
        if (what.type === wanted) resolve(what);
        else if (what.type === 'removed' || what.type === 'refused') reject(new Refused(t('horizon.pcOff')));
      };
    });
  const welcome = hearing('welcome');
  const talk = new Line_(dial(), from.room, { mine, pc: from.pc, name: '' }, { type: 'hello' }, {
    message: (what) => answer?.(what),
    closed: (why) => fail(new Refused(why === 'pcOff' ? t('horizon.pcOff') : LOST)),
  });
  try {
    const hello = await welcome;
    if (hello.type !== 'welcome' || (hello.features ?? 0) < LENDS) throw new Refused(t('horizon.oldPc'));
    for (let at = 0, id = 1; ; id++) {
      const calm = new Promise((go) => setTimeout(go, PACE));
      const coming = hearing('answer');
      if (!talk.send({ type: 'ask', id, request: { do: 'gameFiles', name, at } })) throw new Refused(LOST);
      const said = await coming;
      if (said.type !== 'answer') throw new Refused(LOST);
      if (!said.ok) throw new Refused(String(said.value));
      const { size, sha256, data } = said.value as { size: number; sha256: string; data: string };
      if (!data) throw new Refused(LOST);
      await native('here_game_piece', { at, data });
      at += (data.length / 4) * 3 - (data.endsWith('==') ? 2 : data.endsWith('=') ? 1 : 0);
      tell(Math.min(1, at / size));
      if (at >= size) return await native('here_game_files', { name, sha256 });
      await calm;
    }
  } finally {
    talk.end();
  }
}
