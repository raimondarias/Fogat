/** What is known about each `server.properties` key; the rest are still shown. */
type Kind =
  | { type: 'switch' }
  | { type: 'text' | 'secret' }
  | { type: 'number'; min: number; max: number }
  | { type: 'select'; options: string[] };
export type Property = Kind & { initial?: string };

const on = (initial = 'true'): Property => ({ type: 'switch', initial });
const off = on('false');
const text: Property = { type: 'text' };
const number = (min: number, max: number, initial?: string): Property => ({
  type: 'number',
  min,
  max,
  initial,
});
const select = (options: string[], initial?: string): Property => ({
  type: 'select',
  options,
  initial,
});
const BIG = 2147483647;

export const PROPERTY_GROUPS = {
  game: {
    motd: { type: 'text', initial: 'A Minecraft Server' },
    gamemode: select(['survival', 'creative', 'adventure', 'spectator'], 'survival'),
    'force-gamemode': off,
    difficulty: select(['peaceful', 'easy', 'normal', 'hard'], 'easy'),
    hardcore: off,
    pvp: on(),
    'allow-flight': off,
    'enable-command-block': off,
  },
  players: {
    'max-players': number(1, 100000, '20'),
    'online-mode': on(),
    'white-list': off,
    'enforce-whitelist': off,
    'enforce-secure-profile': on(),
    'player-idle-timeout': number(0, 100000),
    'hide-online-players': off,
    'op-permission-level': select(['1', '2', '3', '4']),
    'function-permission-level': select(['1', '2', '3', '4']),
  },
  world: {
    'level-name': text,
    'level-seed': text,
    'level-type': select(
      ['normal', 'flat', 'large_biomes', 'amplified', 'single_biome_surface'].map((type) => `minecraft:${type}`),
    ),
    'generate-structures': on(),
    'generator-settings': text,
    'allow-nether': on(),
    'spawn-monsters': on(),
    'spawn-animals': on(),
    'spawn-npcs': on(),
    'spawn-protection': number(0, 10000, '16'),
    'max-world-size': number(1, 29999984),
  },
  performance: {
    'view-distance': number(3, 32, '10'),
    'simulation-distance': number(3, 32, '10'),
    'entity-broadcast-range-percentage': number(10, 1000),
    'max-tick-time': number(-1, BIG),
    'max-chained-neighbor-updates': number(-1, BIG),
    'pause-when-empty-seconds': number(-1, BIG),
    'network-compression-threshold': number(-1, BIG),
    'region-file-compression': select(['deflate', 'lz4', 'none']),
    'sync-chunk-writes': on(),
    'use-native-transport': on(),
  },
  network: {
    'server-port': number(1024, 65535, '25565'),
    'server-ip': text,
    'enable-status': on(),
    'prevent-proxy-connections': off,
    'accepts-transfers': off,
    'rate-limit': number(0, BIG),
    'log-ips': on(),
    'enable-query': off,
    'query.port': number(1, 65535),
  },
  pack: {
    'resource-pack': text,
    'resource-pack-sha1': text,
    'resource-pack-id': text,
    'resource-pack-prompt': text,
    'require-resource-pack': off,
    'initial-enabled-packs': text,
    'initial-disabled-packs': text,
  },
  admin: {
    'enable-rcon': off,
    'rcon.port': number(1, 65535),
    'rcon.password': { type: 'secret' },
    'broadcast-rcon-to-ops': on(),
    'broadcast-console-to-ops': on(),
    'enable-jmx-monitoring': off,
    'text-filtering-config': text,
    'text-filtering-version': text,
    'bug-report-link': text,
    debug: off,
  },
} satisfies Record<string, Record<string, Property>>;

/** The ones of Mojang's Bedrock server that people usually change. */
const BEDROCK_GROUPS: Partial<Record<keyof typeof PROPERTY_GROUPS, Record<string, Property>>> = {
  game: {
    'server-name': text,
    motd: text,
    gamemode: select(['survival', 'creative', 'adventure']),
    'force-gamemode': off,
    difficulty: select(['peaceful', 'easy', 'normal', 'hard']),
    'allow-cheats': off,
  },
  players: {
    'max-players': number(1, 100000),
    'online-mode': on(),
    'allow-list': off,
    'default-player-permission-level': select(['visitor', 'member', 'operator']),
    'player-idle-timeout': number(0, 100000),
    'chat-restriction': select(['None', 'Dropped', 'Disabled']),
    'disable-player-interaction': off,
    'disable-persona': off,
    'disable-custom-skins': off,
  },
  world: { 'level-name': text, 'level-seed': text },
  performance: {
    'view-distance': number(5, 512),
    'tick-distance': number(4, 12),
    'max-threads': number(0, 1024),
    'client-side-chunk-generation-enabled': on(),
    'compression-algorithm': select(['zlib', 'snappy']),
    'compression-threshold': number(0, 65535),
  },
  network: { 'server-port': number(1024, 65535), 'enable-lan-visibility': on() },
  pack: { 'texturepack-required': off },
};

/** Only Mojang's file for Bedrock has the first one, and only Chorus the second. */
const isBedrockFile = (saved: Record<string, string>) => 'allow-list' in saved || 'max-threads' in saved;
const groupsOf = (saved: Record<string, string>) =>
  Object.entries(isBedrockFile(saved) ? BEDROCK_GROUPS : PROPERTY_GROUPS) as [
    PropertyGroup,
    Record<string, Property>,
  ][];

export type PropertyGroup = keyof typeof PROPERTY_GROUPS | 'other';

export function propertyOf(key: string, saved: Record<string, string>): Property {
  const value = saved[key] ?? '';
  // Before 1.19 the types of world had other names.
  if (key === 'level-type' && value && !value.includes(':')) {
    return select(['default', 'flat', 'largeBiomes', 'amplified']);
  }
  for (const [, group] of groupsOf(saved)) {
    const known = group[key];
    if (known) return known;
  }
  // From a newer version or a modified server: guessed from its value.
  if (value === 'true' || value === 'false') return { type: 'switch' };
  return { type: /secret|password|token/.test(key) ? 'secret' : 'text' };
}

/** Before its first start a server has no file: only the usual ones are offered. */
export function groupProperties(
  saved: Record<string, string>,
): { group: PropertyGroup; keys: string[] }[] {
  const complete = 'gamemode' in saved || isBedrockFile(saved);
  const listed = new Set<string>();
  const groups: { group: PropertyGroup; keys: string[] }[] = [];
  for (const [group, properties] of groupsOf(saved)) {
    const keys = Object.entries(properties)
      .filter(([key, property]) =>
        key in saved || (!complete && 'initial' in property && COMMON.has(key)),
      )
      .map(([key]) => key);
    keys.forEach((key) => listed.add(key));
    if (keys.length) groups.push({ group, keys });
  }
  const rest = Object.keys(saved).filter((key) => !listed.has(key));
  if (rest.length) groups.push({ group: 'other', keys: rest.sort() });
  return groups;
}

const COMMON = new Set([
  'motd',
  'gamemode',
  'difficulty',
  'hardcore',
  'pvp',
  'allow-flight',
  'enable-command-block',
  'max-players',
  'online-mode',
  'spawn-protection',
  'view-distance',
  'simulation-distance',
  'server-port',
]);
