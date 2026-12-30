/** What a guest may do in a server, as `Permission` in `fogat-remote`. */
export const PERMISSIONS = ['power', 'console', 'command', 'players', 'files', 'content', 'worlds', 'backups', 'settings'] as const;
export type Permission = (typeof PERMISSIONS)[number];

/** Usual sets to start from. Only the permissions themselves are kept. */
export const PROFILES = {
  moderator: ['power', 'console', 'players'],
  developer: ['power', 'console', 'command', 'files', 'content', 'backups', 'settings'],
  admin: [...PERMISSIONS],
} as const satisfies Record<string, readonly Permission[]>;
export type Profile = keyof typeof PROFILES | 'custom';
export const PROFILE_NAMES = ['moderator', 'developer', 'admin', 'custom'] as const satisfies readonly Profile[];

export function profileOf(may: readonly Permission[]): Profile {
  const same = (set: readonly Permission[]) => set.length === may.length && set.every((one) => may.includes(one));
  return (Object.keys(PROFILES) as (keyof typeof PROFILES)[]).find((name) => same(PROFILES[name])) ?? 'custom';
}

/** The shape of a Discord id. */
export const isDiscordId = (text: string) => /^\d{17,20}$/.test(text.trim());
