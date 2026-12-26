/**
 * Reads what a Minecraft server prints: level, origin and kind of each message,
 * the stack traces under their error, and the known problems among them. The
 * message itself is never rewritten: it is shown as the server says it.
 * It imports nothing that needs a browser, so its test runs without one.
 */
import { cut, isStyled, plain, readSpans, type Span } from './ansi.ts';

export type Level = 'error' | 'warn' | 'info' | 'debug';
export type Kind = 'join' | 'leave' | 'chat' | 'ready' | 'text';
export type Filter = 'error' | 'warn' | 'players' | 'info';

export interface RawLine {
  seq: number;
  run: number;
  text: string;
  /** The same with the server's colours, when it gives any. */
  styled?: string;
}

export interface Entry {
  seq: number;
  level: Level;
  kind: Kind;
  time: string;
  /** Plugin, mod or player that speaks, when the message says so. */
  source: string;
  message: string;
  /** The message in pieces of the same look. */
  spans: Span[];
  /** The server chose its colours: Fogat adds none. */
  styled: boolean;
  raw: string;
  /** Lines that belong to this one, such as a stack trace. */
  details: string[];
}

const LEVELS: Record<string, Level> = {
  FATAL: 'error',
  SEVERE: 'error',
  ERROR: 'error',
  WARN: 'warn',
  WARNING: 'warn',
  INFO: 'info',
  DEBUG: 'debug',
  TRACE: 'debug',
};
const NAMES = Object.keys(LEVELS).join('|');
/** Paper and Purpur: `[12:00:00 WARN]: text` */
const SHORT = new RegExp(`^\\[(\\d\\d:\\d\\d:\\d\\d) (${NAMES})\\]: ?(.*)$`);
/** The rest: `[12:00:00] [Server thread/WARN] [mod/]: text`, NeoForge with its date. */
const LONG = new RegExp(
  `^\\[(?:\\S+ )?(\\d\\d:\\d\\d:\\d\\d)(?:\\.\\d+)?\\] \\[.*?/(${NAMES})\\](?:: ?| (?=\\[))(.*)$`,
);
/** Bedrock: `[2026-12-25 07:37:41:454 INFO] text` */
const BEDROCK = new RegExp(`^(?:NO LOG FILE! - )?\\[\\d{4}-\\d\\d-\\d\\d (\\d\\d:\\d\\d:\\d\\d):\\d+ (${NAMES})\\] ?(.*)$`);
/** Lines that only make sense after the previous one. */
const TRACE = /^(\s+at |\s*\.\.\. \d+ (more|common)|\s*(Caused by|Suppressed):|\t|\s+[-+] |(?:[\w$]+\.)+[\w$]*(Exception|Error)\b)/;
const JAVA_ERROR = /^(Error: |Exception in thread|(?:[\w$]+\.)+[\w$]*(Exception|Error)\b|Unrecognized VM option|Invalid maximum heap size)/;

function kindOf(message: string): { kind: Kind; source?: string } {
  const chat = /^(?:\[Not Secure\] )?(?:<([^>]{1,40})>|\[(Server|Rcon)\]) /.exec(message);
  if (chat) return { kind: 'chat', source: chat[1] ?? chat[2] };
  if (/^\S{1,32} joined the game$/.test(message)) return { kind: 'join' };
  if (/^\S{1,32} left the game$/.test(message)) return { kind: 'leave' };
  if (/^Player connected: .+, xuid: \d+/.test(message)) return { kind: 'join' };
  if (/^Player disconnected: .+, xuid: \d+/.test(message)) return { kind: 'leave' };
  if (/^Done \([\d.,]+ ?m?s\)!|^Server started\.$/.test(message)) return { kind: 'ready' };
  // `[Plugin] text` in Paper and `(mod) text` in Fabric.
  const tagged = /^(?:\[([A-Za-z][^\]]{0,90})\]|\(([A-Za-z][^)]{0,90})\))/.exec(message);
  return { kind: 'text', source: tagged?.[1] ?? tagged?.[2] };
}

/** NeoForge says which part of it speaks before the message. */
const LOGGER = /^\[[^\]/]*\/[^\]]*\]: ?/;
/** Paper adds it to what the game itself says since Minecraft 26. */
const SYSTEM = /^System chat: /;

function read(seq: number, raw: string, all: Span[]): Entry | null {
  const found = SHORT.exec(raw) ?? BEDROCK.exec(raw) ?? LONG.exec(raw);
  const [, time, name, message] = found ?? [];
  if (time === undefined || name === undefined || message === undefined) return null;
  // What it is comes from the message alone; what is shown, from all of it.
  const said = message.replace(LOGGER, '').replace(SYSTEM, '');
  const { kind, source } = kindOf(said);
  const spans = cut(all, raw.length - message.length);
  return {
    seq,
    level: LEVELS[name] ?? 'info',
    kind,
    time,
    source: source ?? '',
    message,
    spans,
    styled: isStyled(spans),
    raw,
    details: [],
  };
}

/** Adds new lines to the ones already read. Returns the same list, longer. */
export function append(entries: Entry[], lines: RawLine[]): Entry[] {
  for (const line of lines) {
    const spans = readSpans(line.styled ?? line.text);
    const raw = plain(spans);
    const entry = read(line.seq, raw, spans);
    if (entry) {
      entries.push(entry);
      continue;
    }
    if (!raw.trim()) continue;
    const last = entries.at(-1);
    if (last && (TRACE.test(raw) || (last.level === 'error' && last.time))) {
      // A copy: what is already on screen must notice the change.
      entries[entries.length - 1] = { ...last, details: [...last.details, raw] };
      continue;
    }
    entries.push({
      seq: line.seq,
      level: JAVA_ERROR.test(raw) ? 'error' : 'info',
      kind: 'text',
      time: '',
      source: '',
      message: raw,
      spans,
      styled: isStyled(spans),
      raw,
      details: [],
    });
  }
  return entries;
}

/** What to draw: when the server gives no colours, who speaks is told apart. */
export function piecesOf(entry: Entry): (Span & { source?: boolean })[] {
  const at = entry.source && !entry.styled ? entry.message.indexOf(entry.source) : -1;
  if (at < 0) return entry.spans;
  const end = at + entry.source.length;
  return [
    ...cut(entry.spans, 0, at),
    ...cut(entry.spans, at, end).map((span) => ({ ...span, source: true })),
    ...cut(entry.spans, end),
  ];
}

export function filterOf(entry: Entry): Filter {
  if (entry.level === 'error' || entry.level === 'warn') return entry.level;
  return entry.kind === 'text' || entry.kind === 'ready' ? 'info' : 'players';
}

export type ProblemId =
  | 'eula'
  | 'port'
  | 'pluginJava'
  | 'java'
  | 'memory'
  | 'javaOptions'
  | 'disk'
  | 'locked'
  | 'newerWorld'
  | 'brokenWorld'
  | 'missingMod'
  | 'duplicateMod'
  | 'modConflict'
  | 'clientMod'
  | 'pluginFailed'
  | 'config'
  | 'crash'
  | 'frozen'
  | 'overloaded'
  | 'offline';

export interface Problem {
  id: ProblemId;
  level: 'error' | 'warn';
  /** Name of the plugin, mod, file or port involved; empty when unknown. */
  subject: string;
  /** Java version it asks for, or 0 when the message does not say it. */
  java: number;
  /** Last message about it, to go to it. */
  seq: number;
  count: number;
  /** The whole message, with its trace. */
  text: string;
}

/** The first that matches explains the message. The capture is the subject. */
const RULES: [ProblemId, Problem['level'], RegExp][] = [
  ['eula', 'error', /You need to agree to the EULA/],
  ['port', 'error', /FAILED TO BIND TO PORT|Port \[\d+\] may be in use|Address already in use|Failed to bind to/],
  [
    'pluginJava',
    'error',
    /Could not load (?:plugin )?'?(?:plugins[\\/])?([^'\\/]+?\.jar)[\s\S]*UnsupportedClassVersionError/,
  ],
  [
    'java',
    'error',
    /UnsupportedClassVersionError|compiled by a more recent version of the Java|Unsupported Java detected|requires (?:running the server with )?Java \d+/,
  ],
  [
    'memory',
    'error',
    /OutOfMemoryError|Could not reserve enough space|insufficient memory for the Java|Invalid maximum heap size/,
  ],
  ['javaOptions', 'error', /Unrecognized (?:VM )?option|Conflicting collector combinations|VM option '[^']+' is (?:experimental|diagnostic)/],
  ['disk', 'error', /No space left on device|not enough space on the disk/],
  ['locked', 'error', /session\.lock|already locked \(possibly by other/],
  ['newerWorld', 'error', /chunk saved with newer version|(?:world|level).{0,40}(?:newer|future) version/i],
  [
    'brokenWorld',
    'error',
    /Failed to load level|Failed to read level\.dat|Couldn't load chunk|Region file .*(?:corrupt|truncated)|Chunk file at .* is (?:in the wrong|missing)/i,
  ],
  [
    'missingMod',
    'error',
    /Fix: add \[add:([\w-]+)[\s\S]*Incompatible mods found!|Unknown\/missing dependency plugins: \[([^\]]+)\]|Unknown dependency (\S+?)\.? |requires (?:any version|version \S+(?: or later)?) of ([\w-]+), which is missing|Missing or unsupported mandatory dependencies|Mod \S+ requires (\S+) \S+ or above/,
  ],
  ['duplicateMod', 'error', /Ambiguous plugin name [`'"]?([\w-]+)|DuplicateModsFound|Found duplicate mods/i],
  [
    'clientMod',
    'error',
    /provided by '([\w-]+)'[\s\S]*?environment type SERVER|ModID: ([\w-]+)[\s\S]*?invalid dist DEDICATED_SERVER|invalid dist DEDICATED_SERVER|in environment type SERVER|(?:NoClassDefFoundError|ClassNotFoundException): net[./]minecraft[./]client/,
  ],
  [
    'modConflict',
    'error',
    /Incompatible mods found|Some of your mods are incompatible|ModResolutionException|Mixin apply (?:for mod (\S+) )?failed|incompatible with the following/,
  ],
  [
    'pluginFailed',
    'error',
    /Could not load (?:plugin )?'?(?:plugins[\\/])?([^'\\/]+?\.jar)|Error occurred while enabling (\S+)|Error initializing plugin '?([^' ]+)/,
  ],
  [
    'config',
    'error',
    /InvalidConfigurationException|Cannot load ([^ ]+\.ya?ml)|yaml\.\w+\.\w+Exception|Failed to (?:load|parse) config(?:uration)? (\S+)/,
  ],
  [
    'crash',
    'error',
    /This crash report has been saved to:? .*?([^\\/]+\.txt)|Encountered an unexpected exception|Preparing crash report/,
  ],
  ['frozen', 'error', /A single server tick took|The server has stopped responding!|Considering it to be crashed/],
  ['overloaded', 'warn', /Can't keep up! Is the server overloaded/],
  ['offline', 'warn', /SERVER IS RUNNING IN OFFLINE/],
];

/** Java programs carry the version they need: 61 is Java 17, 65 is Java 21… */
function javaIn(text: string): number {
  const needed = /class file version (\d+)/.exec(text);
  if (needed) return Number(needed[1]) - 44;
  return Number(/requires (?:running the server with )?Java (\d+)/.exec(text)?.[1] ?? 0);
}

/** Known problems, errors first and then the most recent. */
export function findProblems(entries: Entry[]): Problem[] {
  const found = new Map<ProblemId, Problem>();
  for (const [index, entry] of entries.entries()) {
    // Chat could contain any text: players must not raise alarms.
    if (entry.kind !== 'text') continue;
    let text = entry.details.length ? `${entry.raw}\n${entry.details.join('\n')}` : entry.raw;
    if (entry.raw.includes('Incompatible mods found!')) {
      // Fabric explains it in the language of the PC. The lines just before it
      // say the same in a form that never changes.
      const before = entries.slice(Math.max(0, index - 6), index).map((e) => e.raw);
      text = [...before.filter((line) => /: (?:Reason: \[|Fix: add \[)/.test(line)), text].join('\n');
    }
    for (const [id, level, pattern] of RULES) {
      const match = pattern.exec(text);
      if (!match) continue;
      const before = found.get(id);
      const subject = match.slice(1).find(Boolean) ?? before?.subject ?? '';
      const java = javaIn(text) || (before?.java ?? 0);
      found.set(id, { id, level, subject, java, seq: entry.seq, count: (before?.count ?? 0) + 1, text: text.slice(0, 20000) });
      break;
    }
  }
  // "Crash" on its own only helps when nothing else explains it.
  if (found.has('crash') && [...found.values()].some((p) => p.level === 'error' && p.id !== 'crash')) {
    found.delete('crash');
  }
  return [...found.values()].sort((a, b) =>
    a.level === b.level ? b.seq - a.seq : a.level === 'error' ? -1 : 1,
  );
}
