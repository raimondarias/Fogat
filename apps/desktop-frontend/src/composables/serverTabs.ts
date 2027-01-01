import {
  ArchiveIcon,
  CalendarIcon,
  ChartLineIcon,
  FileCogIcon,
  FolderIcon,
  GlobeIcon,
  HeartHandshakeIcon,
  LockOpenIcon,
  PackageClosedIcon,
  RocketIcon,
  ScrollTextIcon,
  ServerIcon,
  SlidersHorizontalIcon,
  SparklesIcon,
  TerminalSquareIcon,
  UsersIcon,
  WorldIcon,
} from '@orbiont/assets';
import type { Component } from 'vue';

import type { TextKey } from '../i18n';
import { phone } from './shell';

/** Sections of a server, by what they are for. The first group has no heading. */
export const TAB_GROUPS = [
  { id: 'nav-main', label: 'nav.group.main', title: null, tabs: ['console', 'metrics', 'players', 'friends'] },
  { id: 'nav-content', label: 'nav.group.content', title: 'nav.group.content', tabs: ['content', 'datapacks', 'worlds', 'files'] },
  { id: 'nav-care', label: 'nav.group.care', title: 'nav.group.care', tabs: ['backups', 'schedules', 'access', 'settings'] },
] as const;
/** Pages behind the one "Configuration" entry of the menu, which links to the first. */
export const CONFIG_TABS = ['settings', 'startup', 'properties', 'gamerules', 'network'] as const;
export const SERVER_TABS = [...new Set([...TAB_GROUPS.flatMap((group) => [...group.tabs]), ...CONFIG_TABS])];
export type ServerTab = (typeof SERVER_TABS)[number];

export const isConfigTab = (tab: ServerTab) => (CONFIG_TABS as readonly ServerTab[]).includes(tab);
/** Menu entry under which a tab is. */
export const menuOf = (tab: ServerTab): ServerTab => (isConfigTab(tab) ? 'settings' : tab);

const PLUGIN_KINDS = ['Paper', 'Purpur', 'Leaf', 'Arclight', 'Spigot', 'Folia', 'Sponge', 'Soulshale'];
const MOD_KINDS = ['Fabric', 'Forge', 'NeoForge', 'Quilt'];
export type JarKind = 'plugin' | 'mod';
/** What a server loads, if anything: an Arclight also has the mods of its variant. */
export function jarsOf(kind = '', variant?: string | null): JarKind[] {
  if (kind === 'Arclight' && variant) return ['plugin', 'mod'];
  if (PLUGIN_KINDS.includes(kind)) return ['plugin'];
  return MOD_KINDS.includes(kind) ? ['mod'] : [];
}
/** CurseForge's plugins are the ones of Bukkit, which these do not run. */
export const isOnCurseforge = (kind = '') => kind !== 'Folia' && kind !== 'Sponge';

/** Mojang's own server for Bedrock. */
export const isBedrock = (kind?: string) => kind === 'Bedrock';
/** A server written in Rust by its own project, still a beta. */
export const isSoulshale = (kind?: string) => kind === 'Soulshale';
/** Minecraft rewritten in Rust by its own project, with a build every day. */
export const isHorizon = (kind?: string) => kind === 'Horizon';
/** New engines whose rough edges are still being found. */
export const isExperimental = (kind?: string) => kind === 'Soulshale' || kind === 'Horizon' || kind === 'Arclight' || kind === 'Folia' || kind === 'Sponge';
/** What does not start on a phone yet: programs made for a computer, and those
 * that open a second Java by themselves, which Android forbids. */
export const startsHere = (kind = '') => !phone || !['Soulshale', 'Horizon', 'Bedrock', 'Forge', 'NeoForge', 'Arclight'].includes(kind);
/** One program, no Java: no memory nor JVM options to choose. */
export const isNative = (kind?: string) => isBedrock(kind) || isSoulshale(kind) || isHorizon(kind);

/** Each server only has the pages of what it can use. */
export function hasTab(tab: ServerTab, kind = ''): boolean {
  if (tab === 'content') return isBedrock(kind) || jarsOf(kind).length > 0;
  return tab !== 'datapacks' || !isBedrock(kind);
}
export const groupsOf = (kind = '') =>
  TAB_GROUPS.map((group) => ({ ...group, tabs: group.tabs.filter((tab) => hasTab(tab, kind)) }));

export function tabOf(value: unknown): ServerTab {
  return SERVER_TABS.find((name) => name === value) ?? 'console';
}

const looks: Record<ServerTab, { label: TextKey; icon: Component }> = {
  console: { label: 'tabs.console', icon: TerminalSquareIcon },
  metrics: { label: 'tabs.metrics', icon: ChartLineIcon },
  players: { label: 'tabs.players', icon: UsersIcon },
  content: { label: 'tabs.mods', icon: PackageClosedIcon },
  datapacks: { label: 'tabs.datapacks', icon: SparklesIcon },
  worlds: { label: 'tabs.worlds', icon: WorldIcon },
  files: { label: 'tabs.files', icon: FolderIcon },
  properties: { label: 'tabs.properties', icon: FileCogIcon },
  startup: { label: 'tabs.startup', icon: RocketIcon },
  schedules: { label: 'tabs.schedules', icon: CalendarIcon },
  backups: { label: 'tabs.backups', icon: ArchiveIcon },
  friends: { label: 'tabs.friends', icon: HeartHandshakeIcon },
  access: { label: 'tabs.access', icon: LockOpenIcon },
  settings: { label: 'tabs.settings', icon: ServerIcon },
  gamerules: { label: 'tabs.gamerules', icon: ScrollTextIcon },
  network: { label: 'tabs.network', icon: GlobeIcon },
};

export function tabLook(tab: ServerTab, kind: string): { label: TextKey; icon: Component } {
  if (tab === 'content' && isBedrock(kind)) return { ...looks.content, label: 'tabs.addons' };
  if (tab === 'content' && kind === 'Arclight') return { ...looks.content, label: 'content.label' };
  return tab === 'content' && jarsOf(kind)[0] === 'plugin' ? { ...looks.content, label: 'tabs.plugins' } : looks[tab];
}

/** How the menu, the heading and the top bar name where one is. */
export function menuLook(tab: ServerTab, kind: string): { label: TextKey; icon: Component } {
  return isConfigTab(tab) ? { label: 'tabs.configuration', icon: SlidersHorizontalIcon } : tabLook(tab, kind);
}
