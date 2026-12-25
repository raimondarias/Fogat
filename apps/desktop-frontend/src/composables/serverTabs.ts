import {
  ArchiveIcon,
  CalendarIcon,
  FileCogIcon,
  FolderIcon,
  HeartHandshakeIcon,
  PackageClosedIcon,
  RocketIcon,
  SettingsIcon,
  TerminalSquareIcon,
  UsersIcon,
  WorldIcon,
} from '@orbiont/assets';
import type { Component } from 'vue';

import type { TextKey } from '../i18n';

/** Sections of a server, by what they are for. */
export const TAB_GROUPS = [
  { title: 'nav.group.main', tabs: ['console', 'players', 'friends'] },
  { title: 'nav.group.content', tabs: ['content', 'worlds', 'files'] },
  { title: 'nav.group.care', tabs: ['backups', 'schedules'] },
  { title: 'nav.group.setup', tabs: ['properties', 'startup', 'settings'] },
] as const;
export const SERVER_TABS = TAB_GROUPS.flatMap((group) => [...group.tabs]);
export type ServerTab = (typeof SERVER_TABS)[number];

export const usesPlugins = (kind: string) => kind === 'Paper' || kind === 'Purpur';

/** Mojang's own server for Bedrock. */
export const isBedrock = (kind?: string) => kind === 'Bedrock';

export function tabOf(value: unknown): ServerTab {
  return SERVER_TABS.find((name) => name === value) ?? 'console';
}

const looks: Record<ServerTab, { label: TextKey; icon: Component }> = {
  console: { label: 'tabs.console', icon: TerminalSquareIcon },
  players: { label: 'tabs.players', icon: UsersIcon },
  content: { label: 'tabs.mods', icon: PackageClosedIcon },
  worlds: { label: 'tabs.worlds', icon: WorldIcon },
  files: { label: 'tabs.files', icon: FolderIcon },
  properties: { label: 'tabs.properties', icon: FileCogIcon },
  startup: { label: 'tabs.startup', icon: RocketIcon },
  schedules: { label: 'tabs.schedules', icon: CalendarIcon },
  backups: { label: 'tabs.backups', icon: ArchiveIcon },
  friends: { label: 'tabs.friends', icon: HeartHandshakeIcon },
  settings: { label: 'tabs.settings', icon: SettingsIcon },
};

export function tabLook(tab: ServerTab, kind: string): { label: TextKey; icon: Component } {
  if (tab === 'content' && isBedrock(kind)) return { ...looks.content, label: 'tabs.addons' };
  return tab === 'content' && usesPlugins(kind)
    ? { ...looks.content, label: 'tabs.plugins' }
    : looks[tab];
}
