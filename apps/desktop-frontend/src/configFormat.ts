/**
 * Reads the simple settings (switches, numbers and texts) of a YAML or TOML
 * file and changes them in place. Everything else, comments included, stays
 * exactly as it was: lists and multi-line values are left to the text editor.
 */
export interface ConfigEntry {
  /** Unique inside the file. */
  id: string;
  key: string;
  /** Parents, from the outermost. */
  section: string[];
  value: string;
  type: 'switch' | 'number' | 'text';
  comment: string;
  line: number;
  /** Columns of the value inside its line. */
  start: number;
  end: number;
}

export type ConfigFormat = 'yaml' | 'toml';

export function formatOf(path: string): ConfigFormat | null {
  if (/\.ya?ml$/i.test(path)) return 'yaml';
  return /\.toml$/i.test(path) ? 'toml' : null;
}

/** Where a value ends, leaving out a trailing comment. `null`: not simple. */
function readValue(rest: string, format: ConfigFormat): { raw: string; value: string } | null {
  const quote = rest[0];
  if (quote === '"' || quote === "'") {
    const pattern = quote === '"' ? /^"((?:[^"\\]|\\.)*)"/ : format === 'yaml' ? /^'((?:[^']|'')*)'/ : /^'([^']*)'/;
    const match = pattern.exec(rest);
    if (!match || !/^\s*(#.*)?$/.test(rest.slice(match[0].length))) return null;
    // TOML multi-line texts open with three quotes.
    if (format === 'toml' && rest.startsWith(quote.repeat(3))) return null;
    if (quote === "'") {
      const inner = match[1] ?? '';
      return { raw: match[0], value: format === 'yaml' ? inner.replaceAll("''", "'") : inner };
    }
    try {
      return { raw: match[0], value: JSON.parse(match[0]) as string };
    } catch {
      return null;
    }
  }
  const raw = rest.replace(/\s+#.*$/, '').trimEnd();
  if (!raw || /^[[{|>&*!#@`%]/.test(raw)) return null;
  if (format === 'toml' && !/^(true|false|[+-]?[\d_.]+(e[+-]?\d+)?)$/i.test(raw)) return null;
  return { raw, value: raw };
}

function typeOf(raw: string): ConfigEntry['type'] {
  if (/^(true|false)$/i.test(raw)) return 'switch';
  return /^[+-]?\d+(\.\d+)?$/.test(raw) ? 'number' : 'text';
}

export function parseConfig(text: string, format: ConfigFormat): ConfigEntry[] {
  const entries: ConfigEntry[] = [];
  const lines = text.split('\n');
  let parents: { indent: number; key: string }[] = [];
  let section: string[] = [];
  let comments: string[] = [];
  /** Lines indented deeper than this belong to a multi-line text. */
  let blockIndent = -1;
  let openBrackets = 0;

  lines.forEach((full, index) => {
    const line = full.replace(/\r$/, '');
    const indent = line.length - line.trimStart().length;
    const body = line.trim();
    if (blockIndent >= 0) {
      if (!body || indent > blockIndent) return;
      blockIndent = -1;
    }
    if (openBrackets > 0) {
      openBrackets += (line.match(/\[/g) ?? []).length - (line.match(/\]/g) ?? []).length;
      return;
    }
    if (!body) {
      comments = [];
      return;
    }
    if (body.startsWith('#')) {
      comments.push(body.replace(/^#+\s?/, '').trim());
      return;
    }
    const comment = comments.filter(Boolean).join(' ');
    comments = [];

    if (format === 'toml') {
      const header = /^\[([^[\]]+)\]/.exec(body);
      if (header) {
        section = (header[1] ?? '').split('.').map((part) => part.trim().replace(/^["']|["']$/g, ''));
        return;
      }
      // Repeated tables have no fixed name to refer to.
      if (body.startsWith('[[')) {
        section = [`[${index}]`];
        return;
      }
    } else if (body.startsWith('- ') || body === '-') {
      return;
    }

    const match = (
      format === 'yaml'
        ? /^(\s*)("[^"]+"|'[^']+'|[^\s:#'"][^:#]*?)\s*:(?:\s+|$)/
        : /^(\s*)("[^"]+"|'[^']+'|[\w.-]+)\s*=\s*/
    ).exec(line);
    if (!match) return;
    const key = (match[2] ?? '').replace(/^["']|["']$/g, '');
    if (format === 'yaml') {
      parents = parents.filter((parent) => parent.indent < indent);
      section = parents.map((parent) => parent.key);
    }
    const start = match[0].length;
    const rest = line.slice(start);
    if (format === 'yaml') {
      if (/^[|>]/.test(rest)) {
        blockIndent = indent;
        return;
      }
      if (!rest || rest.startsWith('#')) {
        parents.push({ indent, key });
        return;
      }
    }
    if (rest.startsWith('[')) {
      openBrackets = (rest.match(/\[/g) ?? []).length - (rest.match(/\]/g) ?? []).length;
      return;
    }
    const found = readValue(rest, format);
    if (!found) return;
    entries.push({
      id: [...section, key].join('\u0000'),
      key,
      section: [...section],
      value: found.value,
      type: typeOf(found.raw),
      comment,
      line: index,
      start,
      end: start + found.raw.length,
    });
  });
  // The same name twice would be ambiguous.
  const seen = new Map<string, number>();
  for (const entry of entries) seen.set(entry.id, (seen.get(entry.id) ?? 0) + 1);
  return entries.filter((entry) => seen.get(entry.id) === 1);
}

function writeValue(value: string, entry: ConfigEntry, format: ConfigFormat): string {
  if (entry.type !== 'text') return value;
  // Always quoted: that way it is a text whatever it contains.
  if (format === 'yaml') return `'${value.replaceAll("'", "''")}'`;
  return JSON.stringify(value);
}

/** Applies the changes (by entry id) to the text they were read from. */
export function applyConfig(
  text: string,
  format: ConfigFormat,
  changes: Record<string, string>,
): string {
  const lines = text.split('\n');
  for (const entry of parseConfig(text, format)) {
    const value = changes[entry.id];
    if (value === undefined || value === entry.value) continue;
    const line = lines[entry.line] ?? '';
    const clean = value.replace(/[\r\n]+/g, ' ');
    lines[entry.line] =
      line.slice(0, entry.start) + writeValue(clean, entry, format) + line.slice(entry.end);
  }
  return lines.join('\n');
}
