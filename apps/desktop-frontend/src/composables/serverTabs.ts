import {
  ArchiveIcon,
  BoxImportIcon,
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

import type { Permission } from '../access';
import type { PlayerList } from '../api';
import { isFar, isShared } from '../farCalls';
import type { TextKey } from '../i18n';
import { may } from './devices';

/** Sections of a server, by what they are for. The first group has no heading. */
export const TAB_GROUPS = [
  { id: 'nav-main', label: 'nav.group.main', title: null, tabs: ['console', 'metrics', 'players', 'friends'] },
  { id: 'nav-content', label: 'nav.group.content', title: 'nav.group.content', tabs: ['content', 'addons', 'datapacks', 'worlds', 'files'] },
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

/** Whether its players and worlds are Bedrock's, whoever made the server. */
export const isBedrock = (kind = '') => ['Bedrock', 'Endstone', 'Altay', 'Chorus'].includes(kind);
/** The ones with Mojang's own server inside, whose licence comes before the download. */
export const isMojangs = (kind?: string) => kind === 'Bedrock' || kind === 'Endstone';
/** Chorus is young: it does not ban, kick nor keep a list of who may join. */
export const isChorus = (kind?: string) => kind === 'Chorus';
export const isAltay = (kind?: string) => kind === 'Altay';
/** Whether the files of one are of any use to the other, like in the core. */
export const canShareFiles = (from: string, to: string) =>
  from === to || (isMojangs(from) && isMojangs(to)) || (!isBedrock(from) && !isBedrock(to));
/** The lists of players that it has. */
export function listsOf(kind = ''): PlayerList[] {
  if (isChorus(kind)) return ['ops'];
  if (isMojangs(kind)) return ['whitelist', 'ops'];
  return isAltay(kind) ? ['whitelist', 'ops', 'bannedPlayers'] : ['whitelist', 'ops', 'bannedPlayers', 'bannedIps'];
}
/** What a young server cannot do yet to who is playing. */
export const cannot = (kind: string | undefined, deed: 'talk' | 'kick' | 'mode' | 'teleport' | 'clear' | 'levels') =>
  (isChorus(kind) && deed !== 'levels') || (isAltay(kind) && deed === 'levels');
/** Servers for Bedrock with plugins of their own, and how their files end. */
export const ownPlugins = (kind = ''): string[] => (kind === 'Altay' ? ['phar'] : kind === 'Endstone' ? ['whl', 'so', 'dll'] : []);
/** Whether what its players carry can be seen. */
export const showsInventory = (kind?: string) => !isChorus(kind) && !isAltay(kind);
/** A server written in Rust by its own project, still a beta. */
export const isSoulshale = (kind?: string) => kind === 'Soulshale';
/** Minecraft rewritten in Rust by its own project, with a build every day. */
export const isHorizon = (kind?: string) => kind === 'Horizon';
/** New engines whose rough edges are still being found. */
export const isExperimental = (kind?: string) => kind === 'Soulshale' || kind === 'Horizon' || kind === 'Arclight' || kind === 'Folia' || kind === 'Sponge' || isChorus(kind);
/** One program, no Java: no memory nor JVM options to choose. */
export const isNative = (kind?: string) => isBedrock(kind) || isSoulshale(kind) || isHorizon(kind);

/** Each server only has the pages of what it can use. */
export function hasTab(tab: ServerTab, kind = ''): boolean {
  if (tab === 'content') return kind === 'Bedrock' || ownPlugins(kind).length > 0 || jarsOf(kind).length > 0;
  // Apart only where there are plugins too.
  if (tab === 'addons') return kind === 'Endstone';
  // It has none.
  if (tab === 'gamerules') return !isAltay(kind);
  return tab !== 'datapacks' || !isBedrock(kind);
}
/** What each page takes in another device. The ones that are not here need that device. */
const FAR: Partial<Record<ServerTab, Permission[]>> = {
  console: ['console'],
  players: [],
  content: ['content'],
  datapacks: ['worlds'],
  worlds: ['worlds'],
  files: ['files'],
  backups: ['backups'],
  schedules: ['settings'],
  startup: ['settings'],
  properties: ['settings'],
  gamerules: ['settings'],
};
/** The pages of one server: its software, and what it lets do from here. */
export function canOpen(tab: ServerTab, id: number, kind = ''): boolean {
  if (!hasTab(tab, kind)) return false;
  if (!isFar(id)) return true;
  // The memory and processor are of whoever shares it.
  if (tab === 'startup' && isShared(id)) return false;
  if (tab === 'content' && isBedrock(kind)) return false;
  const needs = FAR[tab];
  return needs !== undefined && may(id, ...needs);
}
export const configTabsOf = (id: number, kind = '') => CONFIG_TABS.filter((tab) => canOpen(tab, id, kind));
/** The one that was asked for or, if it is not there, the closest. */
export function openable(wanted: ServerTab, id: number, kind = ''): ServerTab {
  if (canOpen(wanted, id, kind)) return wanted;
  const config = isConfigTab(wanted) ? configTabsOf(id, kind)[0] : undefined;
  return config ?? (canOpen('console', id, kind) ? 'console' : 'players');
}
export const groupsOf = (id: number, kind = '') =>
  TAB_GROUPS.map((group) => ({
    ...group,
    tabs: group.tabs.filter((tab) => (tab === 'settings' ? configTabsOf(id, kind).length > 0 : canOpen(tab, id, kind))),
  })).filter((group) => group.tabs.length);

export function tabOf(value: unknown): ServerTab {
  return SERVER_TABS.find((name) => name === value) ?? 'console';
}

const looks: Record<ServerTab, { label: TextKey; icon: Component }> = {
  console: { label: 'tabs.console', icon: TerminalSquareIcon },
  metrics: { label: 'tabs.metrics', icon: ChartLineIcon },
  players: { label: 'tabs.players', icon: UsersIcon },
  content: { label: 'tabs.mods', icon: PackageClosedIcon },
  addons: { label: 'tabs.addons', icon: BoxImportIcon },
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
  if (tab === 'content' && ownPlugins(kind).length) return { ...looks.content, label: 'tabs.plugins' };
  if (tab === 'content' && isBedrock(kind)) return { ...looks.content, label: 'tabs.addons' };
  if (tab === 'content' && kind === 'Arclight') return { ...looks.content, label: 'content.label' };
  return tab === 'content' && jarsOf(kind)[0] === 'plugin' ? { ...looks.content, label: 'tabs.plugins' } : looks[tab];
}

/** How the menu, the heading and the top bar name where one is. */
export function menuLook(tab: ServerTab, kind: string): { label: TextKey; icon: Component } {
  return isConfigTab(tab) ? { label: 'tabs.configuration', icon: SlidersHorizontalIcon } : tabLook(tab, kind);
}
