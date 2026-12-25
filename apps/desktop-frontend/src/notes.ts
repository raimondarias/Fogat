/** The little Markdown release notes are written in. Anything else stays as text. */
export type Inline =
  | { type: 'text' | 'bold' | 'code'; text: string }
  | { type: 'link'; text: string; url: string };

export type Block =
  | { type: 'heading' | 'paragraph'; content: Inline[] }
  | { type: 'list'; items: Inline[][] };

// Only https addresses make a link.
const PIECE = /\*\*(.+?)\*\*|`([^`]+)`|\[([^\]]+)\]\((https:\/\/[^\s)]+)\)/g;

export function parseInline(text: string): Inline[] {
  const pieces: Inline[] = [];
  let end = 0;
  for (const match of text.matchAll(PIECE)) {
    const [whole, bold, code, label, url] = match;
    if (match.index > end) pieces.push({ type: 'text', text: text.slice(end, match.index) });
    if (bold !== undefined) pieces.push({ type: 'bold', text: bold });
    else if (code !== undefined) pieces.push({ type: 'code', text: code });
    else pieces.push({ type: 'link', text: label!, url: url! });
    end = match.index + whole.length;
  }
  if (end < text.length) pieces.push({ type: 'text', text: text.slice(end) });
  return pieces;
}

export function parseNotes(notes: string): Block[] {
  const blocks: Block[] = [];
  // What is being written: the lines of a paragraph, or the items of a list.
  let paragraph: string[] = [];
  let items: string[] = [];
  const flush = () => {
    if (paragraph.length) blocks.push({ type: 'paragraph', content: parseInline(paragraph.join(' ')) });
    if (items.length) blocks.push({ type: 'list', items: items.map(parseInline) });
    paragraph = [];
    items = [];
  };

  for (const line of notes.split(/\r?\n/)) {
    const text = line.trim();
    if (!text) {
      flush();
      continue;
    }
    const heading = /^#{1,3}\s+(.+)$/.exec(text) ?? /^\*\*((?:(?!\*\*).)+)\*\*$/.exec(text);
    const item = /^[-*]\s+(.+)$/.exec(text);
    if (heading) {
      flush();
      blocks.push({ type: 'heading', content: parseInline(heading[1]!) });
    } else if (item) {
      if (paragraph.length) flush();
      items.push(item[1]!);
    } else if (items.length && /^\s/.test(line)) {
      items[items.length - 1] += ` ${text}`;
    } else {
      if (items.length) flush();
      paragraph.push(text);
    }
  }
  flush();
  return blocks;
}
