// What an invitation says, and the modpack that is made with it. Nothing here
// touches the page, so it can be tested on its own.
//
// An invitation comes from somebody else's PC or from a link that anybody can
// write: only what has the right form passes, and it is only shown as text.

export const DOMAIN = 'xero.lol';
const FILES = 'https://cdn.modrinth.com/';
const API = 'https://api.modrinth.com/v2';

const LOADERS = { Fabric: 'fabric-loader', Quilt: 'quilt-loader', Forge: 'forge', NeoForge: 'neoforge' };
const KINDS = ['Vanilla', 'Paper', 'Purpur', 'Leaf', 'Arclight', 'Spigot', 'Folia', 'Sponge', 'Soulshale', 'Horizon', 'Bedrock', 'Endstone', 'Altay', 'Chorus', ...Object.keys(LOADERS)];

const unseen = /[\p{Cc}\u00ad\u061c\u200b-\u200f\u2028-\u202e\u2060-\u206f\ufeff]/gu;
const text = (raw) => (typeof raw === 'string' ? [...raw.replace(unseen, '')].slice(0, 80).join('').trim() : '');
const like = (pattern) => (raw) => (typeof raw === 'string' && pattern.test(raw) ? raw : null);
const version = like(/^[\w.+ -]{1,64}$/);
const address = like(/^[A-Za-z0-9.:[\]-]{1,260}$/);
const modId = like(/^[A-Za-z0-9]{6,16}$/);
const list = (raw, one) => (Array.isArray(raw) ? raw.slice(0, 1000).map(one).filter(Boolean) : []);

/** The invitation with only what makes sense, or `null`. */
export function tidy(raw) {
  if (!raw || typeof raw !== 'object' || !KINDS.includes(raw.kind) || !version(raw.version)) return null;
  return {
    name: text(raw.name),
    kind: raw.kind,
    version: raw.version,
    loader: version(raw.loader),
    java: address(raw.java),
    bedrock: address(raw.bedrock),
    mods: [...new Set(list(raw.mods, modId))],
    others: list(raw.others, text),
    design: tidyDesign(raw.design),
    players: Number.isInteger(raw.players?.online) ? { online: raw.players.online, most: Number.isInteger(raw.players.most) ? raw.players.most : null } : null,
    map: raw.map === true,
  };
}

const color = like(/^#[0-9a-f]{6}$/i);
const image = like(/^[0-9a-f]{32}\.(?:png|jpg)$/);
const long = (raw) => (typeof raw === 'string' ? raw.replace(unseen, (one) => (one === '\n' ? one : '')).slice(0, 2000).trim() : '');
const secure = (raw) => {
  try {
    const url = new URL(raw);
    return url.protocol === 'https:' && !url.username && !url.password ? url : null;
  } catch {
    return null;
  }
};
export const SCENES = ['welcome', 'vanilla', 'paper', 'purpur', 'leaf', 'arclight', 'spigot', 'folia', 'sponge', 'fabric', 'quilt', 'forge', 'neoforge', 'soulshale', 'horizon', 'bedrock', 'endstone', 'altay', 'chorus', 'modpack'];
const picture = (raw) => (SCENES.includes(raw) ? raw : image(raw));

const BLOCKS = {
  join: () => ({}),
  players: () => ({}),
  map: () => ({}),
  text: (raw) => ({ text: long(raw.text) }),
  rules: (raw) => ({ items: list(raw.items, long) }),
  gallery: (raw) => ({ images: list(raw.images, image) }),
  links: (raw) => ({
    links: list(raw.links, (one) => {
      const url = secure(one?.url);
      return url && { url: url.href, host: url.host, label: text(one.label) || url.host };
    }),
  }),
  faq: (raw) => ({ items: list(raw.items, (one) => one && text(one.question) && { question: long(one.question), answer: long(one.answer) }) }),
};

/** How its owner wants the page to look. The edge already checked it: this is in case it did not. */
export function tidyDesign(raw) {
  if (!raw || typeof raw !== 'object') return null;
  const blocks = list(raw.blocks, (one) => (Object.hasOwn(BLOCKS, one?.kind) ? { kind: one.kind, title: text(one.title), ...BLOCKS[one.kind](one) } : null));
  if (!blocks.some((one) => one.kind === 'join')) blocks.push({ kind: 'join' });
  return {
    background: color(raw.background) ?? '#15171b',
    card: color(raw.card) ?? '#1d2026',
    accent: color(raw.accent) ?? '#ff6b1a',
    font: ['rounded', 'serif', 'mono'].includes(raw.font) ? raw.font : 'system',
    corners: ['square', 'round'].includes(raw.corners) ? raw.corners : 'soft',
    centered: raw.centered === true,
    backdrop: picture(raw.backdrop),
    banner: picture(raw.banner),
    logo: image(raw.logo),
    title: text(raw.title),
    intro: long(raw.intro),
    blocks,
  };
}

const parts = (hex) => [1, 3, 5].map((at) => Number.parseInt(hex.slice(at, at + 2), 16));
const light = (hex) => {
  const [r, g, b] = parts(hex).map((one) => (one / 255 <= 0.04045 ? one / 255 / 12.92 : ((one / 255 + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
/** From 1, the same, to 21, black on white. 4.5 can be read. */
export const contrast = (a, b) => (Math.max(light(a), light(b)) + 0.05) / (Math.min(light(a), light(b)) + 0.05);
const mix = (a, b, much) => {
  const other = parts(b);
  return `#${parts(a).map((one, i) => Math.round(one + (other[i] - one) * much).toString(16).padStart(2, '0')).join('')}`;
};

/** Colours of the texts over another one: whatever is chosen, it can be read. */
export function inks(back, accent) {
  const strong = contrast(back, '#ffffff') >= contrast(back, '#101216') ? '#ffffff' : '#101216';
  let soft = strong;
  for (const much of [0.4, 0.3, 0.2, 0.1]) {
    soft = mix(strong, back, much);
    if (contrast(soft, back) >= 4.5) break;
    soft = strong;
  }
  return {
    strong,
    soft,
    text: contrast(mix(strong, back, 0.12), back) >= 4.5 ? mix(strong, back, 0.12) : strong,
    line: mix(back, strong, 0.14),
    raised: mix(back, strong, 0.1),
    link: contrast(accent, back) >= 4.5 ? accent : strong,
  };
}
export const onColor = (hex) => (contrast(hex, '#ffffff') >= contrast(hex, '#101216') ? '#ffffff' : '#101216');

const isName = (raw) => /^[a-z0-9](?:[a-z0-9-]{1,22})[a-z0-9]$/.test(raw);

/** The server whose address this page was opened with. */
export function nameOf(host) {
  const name = host.toLowerCase().endsWith(`.${DOMAIN}`) ? host.toLowerCase().slice(0, -DOMAIN.length - 1) : '';
  return isName(name) && name !== 'join' ? name : null;
}

/** What follows `#`: a name under xero.lol, or the invitation itself. */
export function readLink(hash) {
  const said = hash.replace(/^#/, '');
  if (isName(said)) return { name: said };
  if (!said.startsWith('=')) return null;
  try {
    const bytes = Uint8Array.from(atob(said.slice(1).replace(/-/g, '+').replace(/_/g, '/')), (c) => c.charCodeAt(0));
    const invitation = tidy(JSON.parse(new TextDecoder().decode(bytes)));
    // A design has pictures, which only a server with a name of its own has.
    return invitation && { invitation: { ...invitation, design: null, players: null, map: false } };
  } catch {
    return null;
  }
}

/** `null` when its server is off or does not share an invitation. */
export async function ask(get = fetch) {
  const answer = await get('/invite.json', { credentials: 'omit', cache: 'no-store' });
  if (answer.status === 404) return null;
  if (!answer.ok) throw new Error(`status ${answer.status}`);
  return tidy(await answer.json());
}

async function many(what, ids, get) {
  const found = [];
  // The address of a request cannot be endless.
  for (let i = 0; i < ids.length; i += 100) {
    const answer = await get(`${API}/${what}?ids=${encodeURIComponent(JSON.stringify(ids.slice(i, i + 100)))}`);
    if (!answer.ok) throw new Error(`status ${answer.status}`);
    found.push(...(await answer.json()));
  }
  return found;
}

/** The mods that a player needs, with their files. */
export async function lookUp(ids, get = fetch) {
  const versions = await many('versions', ids, get);
  const projects = new Map((await many('projects', [...new Set(versions.map((v) => v.project_id))], get)).map((p) => [p.id, p]));
  const mods = [];
  for (const one of versions) {
    const project = projects.get(one.project_id);
    // These would not even open in a player's game.
    if (project?.client_side === 'unsupported') continue;
    const file = one.files.find((f) => f.primary) ?? one.files[0];
    const fine =
      file?.url.startsWith(FILES) && /^[^/\\\p{Cc}]{1,200}\.jar$/u.test(file.filename) && file.hashes?.sha1 && file.hashes?.sha512;
    if (!fine) continue;
    mods.push({ title: text(project?.title) || file.filename, icon: project?.icon_url?.startsWith(FILES) ? project.icon_url : null, file });
  }
  const known = new Set(versions.map((v) => v.id));
  return {
    mods: mods.sort((a, b) => a.title.localeCompare(b.title)),
    /** Versions that are no longer on Modrinth. */
    gone: ids.filter((id) => !known.has(id)).length,
  };
}

export const canPack = (invitation) => Boolean(LOADERS[invitation.kind] && invitation.loader);

/**
 * Opens the invitation in Orbiont, which asks before installing anything. The
 * same link that this page got; nothing when it could not do anything with it.
 */
export function orbiontLink(invitation, said) {
  // Windows cuts very long links.
  const fits = said && said.length <= 1800;
  const able = invitation.java && (!LOADERS[invitation.kind] || invitation.loader);
  return fits && able ? `orbiont://join/${said}` : null;
}

/** The `modrinth.index.json` that launchers read. */
export function packIndex(invitation, mods) {
  return {
    formatVersion: 1,
    game: 'minecraft',
    versionId: '1',
    name: invitation.name || 'Fogat',
    files: mods.map(({ file }) => ({
      path: `mods/${file.filename}`,
      hashes: { sha1: file.hashes.sha1, sha512: file.hashes.sha512 },
      env: { client: 'required', server: 'required' },
      downloads: [file.url],
      fileSize: file.size,
    })),
    dependencies: { minecraft: invitation.version, [LOADERS[invitation.kind]]: invitation.loader },
  };
}

function crc32(bytes) {
  let crc = ~0;
  for (const byte of bytes) {
    crc ^= byte;
    for (let i = 0; i < 8; i++) crc = (crc >>> 1) ^ (crc & 1 ? 0xedb88320 : 0);
  }
  return ~crc >>> 0;
}

/** A `.zip` with only one file, without compressing it. */
export function zipOf(name, content) {
  const title = new TextEncoder().encode(name);
  const data = new TextEncoder().encode(content);
  const part = (length, fields) => {
    const view = new DataView(new ArrayBuffer(length));
    for (const [at, size, value] of fields) size === 2 ? view.setUint16(at, value, true) : view.setUint32(at, value, true);
    return new Uint8Array(view.buffer);
  };
  // From the version to the length of the name, the same in both headers.
  // Its date is the first one that a zip can have, and its name is UTF-8.
  const common = (at) => [
    [at, 2, 20],
    [at + 2, 2, 0x800],
    [at + 8, 2, 0x21],
    [at + 10, 4, crc32(data)],
    [at + 14, 4, data.length],
    [at + 18, 4, data.length],
    [at + 22, 2, title.length],
  ];
  const local = part(30, [[0, 4, 0x04034b50], ...common(4)]);
  const central = part(46, [[0, 4, 0x02014b50], [4, 2, 20], ...common(6)]);
  const start = local.length + title.length + data.length;
  const end = part(22, [
    [0, 4, 0x06054b50],
    [8, 2, 1],
    [10, 2, 1],
    [12, 4, central.length + title.length],
    [16, 4, start],
  ]);
  return new Blob([local, title, data, central, title, end], { type: 'application/x-modrinth-modpack+zip' });
}

export const makePack = (invitation, mods) => zipOf('modrinth.index.json', JSON.stringify(packIndex(invitation, mods), null, 2));

/** A name that any system accepts for a file. */
export function fileName(name) {
  const plain = name.replace(/[<>:"/\\|?*.]+/g, ' ').replace(/\s+/g, ' ').trim();
  return `${plain || 'Fogat'}.mrpack`;
}

/** Host and port of an address of Bedrock. */
export function bedrockParts(at) {
  const found = /^(.+):(\d{1,5})$/.exec(at);
  return found ? { host: found[1], port: found[2] } : { host: at, port: '19132' };
}

/** Opens Minecraft Bedrock with the server already written. */
export function bedrockLink(name, at) {
  const { host, port } = bedrockParts(at);
  return `minecraft://?addExternalServer=${encodeURIComponent(name.replaceAll('|', ' ') || host)}|${host}:${port}`;
}
