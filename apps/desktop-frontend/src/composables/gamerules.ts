/** How rules are grouped on screen, by canonical key: the newest name in snake_case
 * when there is one. */
export const RULE_GROUPS = [
  {
    title: 'gamerules.group.players',
    keys: [
      'keep_inventory', 'immediate_respawn', 'natural_health_regeneration', 'pvp', 'fall_damage', 'fire_damage',
      'drowning_damage', 'freeze_damage', 'players_sleeping_percentage', 'respawn_radius', 'limited_crafting',
      'locator_bar', 'ender_pearls_vanish_on_death', 'allow_entering_nether_using_portals',
      'players_nether_portal_default_delay', 'players_nether_portal_creative_delay', 'elytra_movement_check',
      'player_movement_check', 'disableElytraMovementCheck', 'disablePlayerMovementCheck',
      'spectators_generate_chunks', 'recipesunlock', 'showcoordinates', 'showdaysplayed',
    ],
  },
  {
    title: 'gamerules.group.mobs',
    keys: [
      'spawn_mobs', 'spawn_monsters', 'mob_griefing', 'spawn_phantoms', 'spawn_patrols', 'spawn_wandering_traders',
      'spawn_wardens', 'spawner_blocks_work', 'raids', 'disableRaids', 'universal_anger', 'forgive_dead_players',
      'max_entity_cramming',
    ],
  },
  {
    title: 'gamerules.group.world',
    keys: [
      'advance_time', 'advance_weather', 'random_tick_speed', 'doFireTick', 'allowFireTicksAwayFromPlayer',
      'fire_spread_radius_around_player', 'tnt_explodes', 'respawnblocksexplode', 'spread_vines',
      'water_source_conversion', 'lava_source_conversion', 'max_snow_accumulation_height', 'max_minecart_speed',
      'spawnChunkRadius', 'global_sound_events',
    ],
  },
  {
    title: 'gamerules.group.drops',
    keys: [
      'block_drops', 'entity_drops', 'mob_drops', 'projectiles_can_break_blocks', 'block_explosion_drop_decay',
      'mob_explosion_drop_decay', 'tnt_explosion_drop_decay',
    ],
  },
  {
    title: 'gamerules.group.chat',
    keys: [
      'show_death_messages', 'show_advancement_messages', 'send_command_feedback', 'command_block_output',
      'log_admin_commands', 'command_blocks_work', 'reduced_debug_info', 'max_command_sequence_length',
      'max_command_forks', 'max_block_modifications', 'functioncommandlimit', 'showtags', 'showbordereffect',
      'showrecipemessages',
    ],
  },
] as const satisfies { title: string; keys: string[] }[];

const MAX = 2147483647;
/** The rest start at 0. For the fire, -1 means everywhere. */
const LIMITS: Record<string, [number, number]> = {
  fire_spread_radius_around_player: [-1, MAX],
  max_snow_accumulation_height: [0, 8],
  max_minecart_speed: [1, 1000],
  functioncommandlimit: [0, 10000],
  max_command_forks: [1, MAX],
  max_block_modifications: [1, MAX],
};
/** The least and the most a rule with a number can be. */
export const ruleLimits = (id: string): [number, number] => LIMITS[id.replace(/^minecraft:/, '')] ?? [0, MAX];

/** Older names that changed by more than case and underscores. The `disable…`
 * ones mean the opposite of their successors, so they are not here. */
const RENAMED: Record<string, string> = {
  announceAdvancements: 'show_advancement_messages',
  doTileDrops: 'block_drops',
  doEntityDrops: 'entity_drops',
  doMobLoot: 'mob_drops',
  commandBlocksEnabled: 'command_blocks_work',
  commandModificationBlockLimit: 'max_block_modifications',
  maxCommandForkCount: 'max_command_forks',
  maxCommandChainLength: 'max_command_sequence_length',
  minecartMaxSpeed: 'max_minecart_speed',
  doImmediateRespawn: 'immediate_respawn',
  doLimitedCrafting: 'limited_crafting',
  naturalRegeneration: 'natural_health_regeneration',
  spawnRadius: 'respawn_radius',
  doMobSpawning: 'spawn_mobs',
  doPatrolSpawning: 'spawn_patrols',
  doInsomnia: 'spawn_phantoms',
  doTraderSpawning: 'spawn_wandering_traders',
  doWardenSpawning: 'spawn_wardens',
  spawnerBlocksEnabled: 'spawner_blocks_work',
  doDaylightCycle: 'advance_time',
  doWeatherCycle: 'advance_weather',
  snowAccumulationHeight: 'max_snow_accumulation_height',
  doVinesSpread: 'spread_vines',
};

const plain = (id: string) => id.replace(/^minecraft:/i, '').replaceAll('_', '').toLowerCase();

const KEYS = new Map<string, string>([
  ...RULE_GROUPS.flatMap((group) => group.keys).map((key): [string, string] => [plain(key), key]),
  ...Object.entries(RENAMED).map(([old, key]): [string, string] => [plain(old), key]),
]);

/** Canonical key of a rule, whatever the version calls it; unknown ones (from mods) have none. */
export const ruleKey = (id: string): string | undefined => KEYS.get(plain(id));
