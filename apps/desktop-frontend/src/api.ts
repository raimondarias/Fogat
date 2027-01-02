import type { Permission } from './access';
import { invoke as invokeHere } from '@tauri-apps/api/core';

import { maskSensitive } from './composables/privacy';
import { farCall, isFar } from './farCalls';
import { tBackend } from './i18n';
import type { MetricRow } from './metrics';

import type { PageDesign } from './pageDesign';

/** To the core of this PC or, for a server of another device, to that device. */
async function invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  const id = args?.serverId;
  if (!args || typeof id !== 'number' || !isFar(id)) return invokeHere<T>(command, args);
  const call = farCall(command, id, args);
  if (!call) throw new Error('That request is not valid.');
  const { device, request, read } = call;
  return read(await invokeHere('far_ask', { device, request })) as T;
}

export interface ServerRecord {
  id: number;
  name: string;
  kind: string;
  version: string;
  ramMb: number;
  createdAt: string;
  dirPath: string;
  jarName: string | null;
  installed: boolean;
  javaMajor: number | null;
  /** For an Arclight, `forge`, `neoforge` or `fabric`; `custom` with one's own server.jar. */
  variant: string | null;
}

export interface NewServerInput {
  name: string;
  kind: string;
  version: string;
  ramMb: number;
  /** For an Arclight, `forge`, `neoforge` or `fabric`; `custom` with one's own server.jar. */
  variant?: string | null;
}

export interface Settings {
  language: string;
  theme: string;
  /** Name in `ACCENTS`, or `#rrggbb`. */
  accent: string;
  density: string;
  interfaceSize: string;
  reduceMotion: boolean;
  serversDir: string;
  /** 0 for no automatic backups. */
  backupsIntervalHours: number;
  /** How many backups a server keeps, automatic or not. */
  backupsKept: number;
  backupsLimitMb: number;
  /** Days a deleted file stays in the trash; 0 until it is emptied by hand. */
  trashDays: number;
  /** When the window is closed with servers on: `ask`, `background` or `stop`. */
  closeAction: string;
  /** `pending`, `done` or `skipped`: the guided welcome for new people. */
  welcomeTour: 'pending' | 'done' | 'skipped';
  /** Fewer options on screen for someone who has never run a server. */
  simpleMode: boolean;
  /** Masks addresses, paths and accounts on screen while streaming. */
  streamerMode: boolean;
}

/** Icon of the app in the Dock or taskbar, while it is open. */
export function setAppIcon(color: string): Promise<void> {
  return invoke<void>('set_app_icon', { color });
}

export interface BackupInfo {
  fileName: string;
  kind: string;
  sizeBytes: number;
  createdAt: string;
  /** Cannot be deleted, not even by the space limit. */
  locked: boolean;
}

export interface ProjectSummary {
  projectId: string;
  slug: string;
  title: string;
  author: string;
  description: string;
  iconUrl: string | null;
  downloads: number;
  follows: number;
  updated: string | null;
  categories: string[];
}

/** A server that has only mods or only plugins takes both names as the same.
 * The last three are only on CurseForge, and the last two only for Bedrock. */
export type ContentKind = 'mod' | 'plugin' | 'modpack' | 'datapack' | 'world' | 'addon' | 'texture';
export const SORTS = ['relevance', 'downloads', 'follows', 'newest', 'updated'] as const;

export interface ContentFilters {
  query: string;
  categories: string[];
  loaders: string[];
  gameVersion: string | null;
  /** Whether the players need it too. */
  side: 'serverOnly' | 'both' | null;
  sort: (typeof SORTS)[number];
  /** Projects left out of the results. */
  hide: string[];
  limit: number;
  offset: number;
}

export interface SearchPage {
  hits: ProjectSummary[];
  total: number;
}

export interface ContentVersion {
  id: string;
  versionNumber: string;
  versionType: string;
  gameVersions: string[];
  loaders: string[];
  datePublished: string | null;
  downloads: number;
  size: number;
}

export interface WorldInfo {
  name: string;
  active: boolean;
  sizeBytes: number;
  modified: number | null;
  version: string | null;
}

export interface DatapackView {
  fileName: string;
  sizeBytes: number;
  valid: boolean;
  title: string | null;
  projectId: string | null;
}

export interface InstalledModView {
  fileName: string;
  title: string | null;
  /** Missing for files Fogat did not install: they cannot be updated from here. */
  projectId: string | null;
  versionId: string | null;
  sizeBytes: number;
  enabled: boolean;
  /** In the folder of mods: an Arclight has plugins too. */
  isMod: boolean;
}

export type SoulshaleDownloadKind = 'native' | 'wasm';

/** A plugin of the list of soulshale.org. */
export interface SoulshalePlugin {
  projectId: string;
  title: string;
  /** `owner/name` on GitHub. */
  repo: string;
  description: string;
  /** Free text, in lower case. */
  category: string;
  iconUrl: string | null;
  stars: number;
  updatedAt: string | null;
  version: string;
  publishedAt: string | null;
  /** Empty when it was not made for this PC. */
  downloads: { kind: SoulshaleDownloadKind; size: number }[];
}

export interface FileEntry {
  name: string;
  isDir: boolean;
  sizeBytes: number;
  modified: number | null;
}

export interface TextFile {
  text: string;
  revision: string;
  /** Another device may only let it be read. */
  editable?: boolean;
}

export interface PackInfo {
  name: string;
  kind: string;
  version: string;
}

export interface KnownPlayer {
  name: string;
  uuid: string | null;
  online: boolean;
  op: boolean;
  whitelisted: boolean;
  banned: boolean;
  lastSeen: number | null;
  playedMinutes: number | null;
  banReason: string | null;
  /** Seconds since 1970; `null` for a ban without an end. */
  bannedUntil: number | null;
}

export interface ModUpdate {
  fileName: string;
  versionNumber: string;
}

export interface MrpackOutcome {
  downloaded: number;
  skipped: number;
}

export interface ServerState {
  id: number;
  installed: boolean;
  eula: boolean | null;
  running: boolean;
  /** The world has loaded and players can join. */
  ready: boolean;
  players: string[];
  /** Seconds since 1970, while it is running. */
  startedAt: number | null;
  /** When it closed by itself, until it is started again. */
  crashedAt: number | null;
  /** Off until someone wants to come in. */
  asleep: boolean;
  /** A backup, installation or similar is using the server's files. */
  busy: boolean;
  /** Its updates are being checked, which can be cancelled. */
  checking: boolean;
  dirPath: string;
  port: number;
  maxPlayers: number | null;
  whitelist: boolean;
  tunnelEnabled: boolean;
}

export interface ConsoleLine {
  seq: number;
  /** Which start of the server printed it. */
  run: number;
  text: string;
  /** The same with the server's colours. An older Fogat does not say it. */
  styled?: string;
}

export interface FolderInfo {
  name: string;
  looksLikeServer: boolean;
  kind: string | null;
  version: string | null;
}

export interface TunnelInfo {
  address: string | null;
  enabled: boolean;
  /** Why playit.gg keeps it offline, when the connection is not the reason. */
  problem: 'overLimit' | 'disabled' | null;
}

export interface PlayerEntry {
  name: string;
  uuid: string | null;
  level: number | null;
  reason: string | null;
}

export type PlayerList = 'whitelist' | 'ops' | 'bannedPlayers' | 'bannedIps';

/** Server types offered by the create form (proper names, not translated). */
export const SERVER_KINDS = [
  'Vanilla',
  'Soulshale',
  'Horizon',
  'Bedrock',
  'Endstone',
  'Altay',
  'Chorus',
  'Paper',
  'Purpur',
  'Leaf',
  'Arclight',
  'Spigot',
  'Folia',
  'Sponge',
  'Fabric',
  'Forge',
  'NeoForge',
  'Quilt',
] as const;

export function listServers(): Promise<ServerRecord[]> {
  return invoke<ServerRecord[]>('list_servers');
}

export function createServer(input: NewServerInput): Promise<ServerRecord> {
  return invoke<ServerRecord>('create_server', { input });
}

export function getSettings(): Promise<Settings> {
  return invoke<Settings>('get_settings');
}

export function saveSettings(settings: Settings): Promise<Settings> {
  return invoke<Settings>('save_settings', { settings });
}

export function setWelcomeTour(value: Settings['welcomeTour']): Promise<Settings> {
  return invoke<Settings>('set_welcome_tour', { value });
}

export function listVersions(kind: string): Promise<string[]> {
  return invoke<string[]>('list_versions', { kind });
}

export interface MemoryInfo {
  totalMb: number;
  suggestedMb: number;
  cpuCores: number;
}

export function memoryInfo(): Promise<MemoryInfo | null> {
  return invoke<MemoryInfo | null>('memory_info');
}

export interface JavaInfo {
  major: number;
  configuredPath: string | null;
  resolvedPath: string | null;
  managed: boolean;
}

/** Java versions installable from Settings (like in Orbiont). */
export const JAVA_MAJORS = [25, 21, 17, 8] as const;

export function listJavas(): Promise<JavaInfo[]> {
  return invoke<JavaInfo[]>('list_javas');
}

export function installJava(major: number): Promise<JavaInfo> {
  return invoke<JavaInfo>('install_java', { major });
}

export function detectJava(major: number): Promise<JavaInfo> {
  return invoke<JavaInfo>('detect_java', { major });
}

export function setJavaPath(major: number, path: string | null): Promise<JavaInfo> {
  return invoke<JavaInfo>('set_java_path', { major, path });
}

export function getServerState(serverId: number): Promise<ServerState> {
  return invoke<ServerState>('get_server_state', { serverId });
}

export function listServerStates(): Promise<ServerState[]> {
  return invoke<ServerState[]>('list_server_states');
}

export function consoleHistory(serverId: number): Promise<ConsoleLine[]> {
  return invoke<ConsoleLine[]>('console_history', { serverId });
}

export function localAddress(): Promise<string | null> {
  return invoke<string | null>('local_address');
}

export function renameServer(serverId: number, name: string): Promise<ServerRecord> {
  return invoke<ServerRecord>('rename_server', { serverId, name });
}

export function deleteServer(serverId: number, deleteFiles: boolean): Promise<void> {
  return invoke('delete_server', { serverId, deleteFiles });
}

/** Downloads the newest build of the version it has; nothing else changes. */
export function reinstallServer(serverId: number): Promise<ServerRecord> {
  return invoke<ServerRecord>('reinstall_server', { serverId });
}

export function changeVersion(serverId: number, version: string, keepBackup: boolean): Promise<ServerRecord> {
  return invoke<ServerRecord>('change_version', { serverId, version, keepBackup });
}

export function setWhitelist(serverId: number, enabled: boolean): Promise<void> {
  return invoke('set_whitelist', { serverId, enabled });
}

export function inspectServerFolder(path: string): Promise<FolderInfo> {
  return invoke<FolderInfo>('inspect_server_folder', { path });
}

export function openLogsFolder(): Promise<void> {
  return invoke('open_logs_dir');
}

export function openLink(link: 'eula' | 'privacy' | 'playit' | 'xerohost' | 'xerohostPanel' | 'xerohostKey' | 'horizon' | 'edge' | 'shared'): Promise<void> {
  return invoke('open_link', { link });
}

/** Answer to closing the window with servers on: hide it, or stop them and quit. */
export function closeApp(choice: 'background' | 'stop', remember: boolean): Promise<void> {
  return invoke('close_app', { choice, remember });
}

export function forceExit(): Promise<void> {
  return invoke('force_exit');
}

export function tunnelStatus(): Promise<{ linked: boolean; connected: boolean }> {
  return invoke('tunnel_status');
}

export function tunnelLinkStart(): Promise<{ code: string; url: string }> {
  return invoke('tunnel_link_start');
}

export function tunnelLinkCheck(
  code: string,
): Promise<'waiting' | 'linked' | 'rejected' | 'expired'> {
  return invoke('tunnel_link_check', { code });
}

export function tunnelUnlink(): Promise<void> {
  return invoke('tunnel_unlink');
}

export function tunnelInfo(serverId: number): Promise<TunnelInfo | null> {
  return invoke<TunnelInfo | null>('tunnel_info', { serverId });
}

export function tunnelEnable(serverId: number): Promise<TunnelInfo> {
  return invoke<TunnelInfo>('tunnel_enable', { serverId });
}

export function tunnelDisable(serverId: number): Promise<void> {
  return invoke('tunnel_disable', { serverId });
}

export function installServer(serverId: number): Promise<ServerRecord> {
  return invoke<ServerRecord>('install_server', { serverId });
}

/** What a .jar of the person is; nothing in what could not be told. */
export interface JarInfo {
  kind: string | null;
  version: string | null;
}
export function inspectServerJar(path: string): Promise<JarInfo> {
  return invoke<JarInfo>('inspect_server_jar', { path });
}

/** Copies the person's own server.jar to a server that has one. */
export function useServerJar(serverId: number, path: string, version: string): Promise<ServerRecord> {
  return invoke<ServerRecord>('use_server_jar', { serverId, path, version });
}

export function startServer(serverId: number): Promise<void> {
  return invoke('start_server', { serverId });
}

export function stopServer(serverId: number, force: boolean): Promise<boolean> {
  return invoke<boolean>('stop_server', { serverId, force });
}

export function restartServer(serverId: number): Promise<void> {
  return invoke('restart_server', { serverId });
}

export function sendConsoleCommand(serverId: number, command: string): Promise<void> {
  return invoke('send_console_command', { serverId, command });
}

export interface NewVersion {
  version: string;
  /** What is new, as Markdown written by us. */
  notes: string;
}
export type UpdateStep = { step: 'downloading'; percent: number | null } | { step: 'installing' };

/** A newer Fogat, or `null` if this is the last one. */
export function findUpdate(): Promise<NewVersion | null> {
  return invoke('find_update');
}

/** Installs it and opens Fogat again; servers stay on. Says how it goes in `app-update`. */
export function installUpdate(): Promise<void> {
  return invoke('install_update');
}

export type StartupPreset = 'none' | 'g1' | 'zgc' | 'memory' | 'shared' | 'mods' | 'modpack' | 'players' | 'worldgen' | 'custom';

export interface Startup {
  preset: StartupPreset;
  /** Takes all the memory when starting instead of growing little by little. */
  reserveRam: boolean;
  /** Processor cores it works with; `null` for all of them. */
  cpuCores: number | null;
  /** Options of the `custom` preset, kept while another one is in use. */
  custom: string;
  javaArgs: string;
  serverArgs: string;
  /** Chosen by the person; otherwise the one its version needs. */
  javaMajor: number | null;
  autoStart: boolean;
  restartOnCrash: boolean;
  /** Minutes without players until it goes to sleep; 0 is never. */
  sleepAfter: number;
  /** What players read while it sleeps. */
  sleepTexts: { list: string; waking: string; denied: string };
}

export interface StartupInfo extends Startup {
  ramMb: number;
  recommendedJava: number | null;
  /** Only from another device: what it has, and what it does not tell. */
  there?: { hasCustom: boolean; totalMb: number | null; cores: number | null };
}

export function getStartup(serverId: number): Promise<StartupInfo> {
  return invoke<StartupInfo>('get_startup', { serverId });
}

export interface StartupPreview {
  /** Everything after `java`, exactly as it will be used. */
  arguments: string[];
  /** The same, as it would be written. */
  command: string;
  /** What a custom optimization starts from. */
  tuning: string;
}

export function previewStartup(serverId: number, ramMb: number, startup: Startup): Promise<StartupPreview> {
  return invoke<StartupPreview>('preview_startup', { serverId, ramMb, startup });
}

/** Turns a command written by the person into the options of the form. */
export function readStartupCommand(serverId: number, command: string, startup: Startup): Promise<{ ramMb: number; startup: Startup }> {
  return invoke('read_startup_command', { serverId, command, startup });
}

export function saveStartup(serverId: number, ramMb: number, startup: Startup): Promise<void> {
  return invoke<void>('save_startup', { serverId, ramMb, startup });
}

export interface StorageStatus {
  bytes: number | null;
  limitGb: number | null;
}

/** Everything the metrics page shows, in one answer. */
export interface ServerMetrics {
  /** The clock the rows go by, in seconds since 1970. */
  now: number;
  /** Whether `rows` is the whole day or only what is new. */
  whole: boolean;
  rows: MetricRow[];
  /** `null` while the server is off. */
  current: { cpu: number; memoryMb: number } | null;
  memoryLimitMb: number | null;
  /** Processors the server may use: 100 % of CPU is all of them. */
  cores: number;
  storage: StorageStatus;
}

/** The whole day without `after`; with it, what is new from that row on. */
export function serverMetrics(serverId: number, after: number | null): Promise<ServerMetrics> {
  return invoke<ServerMetrics>('server_metrics', { serverId, after });
}

/** With `refresh`, an old measure is taken again in the background. */
export function storageStatus(serverId: number, refresh = false): Promise<StorageStatus> {
  return invoke<StorageStatus>('storage_status', { serverId, refresh });
}

export function setStorageLimit(serverId: number, limitGb: number | null): Promise<void> {
  return invoke<void>('set_storage_limit', { serverId, limitGb });
}

export type ScheduleAction = 'restart' | 'start' | 'stop' | 'backup' | 'command';

export type ScheduleWhen =
  /** `minute` from midnight; `days` from 0 (Monday) to 6. */
  { type: 'daily'; minute: number; days: number[] } | { type: 'every'; minutes: number };

export interface SchedulePlan {
  action: ScheduleAction;
  when: ScheduleWhen;
  command: string;
  /** Said in the chat one minute before stopping or restarting. */
  warning: string;
  enabled: boolean;
}

export interface Schedule {
  id: number;
  serverId: number;
  plan: SchedulePlan;
  since: number;
  lastRun: number | null;
  lastError: string | null;
}

export function listSchedules(serverId: number): Promise<Schedule[]> {
  return invoke<Schedule[]>('list_schedules', { serverId });
}

export function saveSchedule(serverId: number, scheduleId: number | null, plan: SchedulePlan): Promise<void> {
  return invoke<void>('save_schedule', { serverId, scheduleId, plan });
}

export function deleteSchedule(serverId: number, scheduleId: number): Promise<void> {
  return invoke<void>('delete_schedule', { serverId, scheduleId });
}

export function runSchedule(serverId: number, scheduleId: number): Promise<void> {
  return invoke<void>('run_schedule', { serverId, scheduleId });
}

export function openServerFolder(serverId: number): Promise<void> {
  return invoke('open_server_dir', { serverId });
}

export function acceptEula(serverId: number): Promise<void> {
  return invoke('accept_eula', { serverId });
}

export function getProperties(serverId: number): Promise<Record<string, string>> {
  return invoke<Record<string, string>>('get_properties', { serverId });
}

export function saveProperties(
  serverId: number,
  propertiesMap: Record<string, string>,
): Promise<void> {
  return invoke('save_properties', { serverId, propertiesMap });
}

export type RuleValue = boolean | number;
export interface GameRules {
  world: string;
  /** False until the server has been started once. */
  created: boolean;
  rules: { id: string; value: RuleValue }[];
}

export function readGamerules(serverId: number): Promise<GameRules> {
  return invoke<GameRules>('read_gamerules', { serverId });
}

/** Only the changed rules; answers with the new state. */
export function saveGamerules(serverId: number, changes: Record<string, RuleValue>): Promise<GameRules> {
  return invoke<GameRules>('save_gamerules', { serverId, changes });
}

export function listPlayers(serverId: number, list: PlayerList): Promise<PlayerEntry[]> {
  return invoke<PlayerEntry[]>('list_players', { serverId, list });
}

export function addPlayer(
  serverId: number,
  list: PlayerList,
  name: string,
  reason?: string,
  /** Seconds since 1970; only for bans. */
  until?: number,
): Promise<PlayerEntry[]> {
  return invoke<PlayerEntry[]>('add_player', {
    serverId,
    list,
    name,
    reason: reason?.trim() ? reason.trim() : null,
    until: until ?? null,
  });
}

export function removePlayer(
  serverId: number,
  list: PlayerList,
  name: string,
): Promise<PlayerEntry[]> {
  return invoke<PlayerEntry[]>('remove_player', { serverId, list, name });
}

export function importServer(
  input: NewServerInput,
  sourcePath: string,
): Promise<ServerRecord> {
  return invoke<ServerRecord>('import_server', { input, sourcePath });
}

export function listBackups(serverId: number): Promise<BackupInfo[]> {
  return invoke<BackupInfo[]>('list_backups', { serverId });
}

export function createBackup(serverId: number): Promise<BackupInfo> {
  return invoke<BackupInfo>('create_backup', { serverId });
}

export function restoreBackup(serverId: number, fileName: string): Promise<void> {
  return invoke('restore_backup', { serverId, fileName });
}

export function deleteBackup(serverId: number, fileName: string): Promise<void> {
  return invoke('delete_backup', { serverId, fileName });
}

export function lockBackup(serverId: number, fileName: string, locked: boolean): Promise<void> {
  return invoke('lock_backup', { serverId, fileName, locked });
}

/** `keep` needs both to share their files; `erase` leaves no backup behind. */
export type OldFiles = 'keep' | 'clean' | 'erase';

export interface NewSoftware {
  kind: string;
  version: string;
  files: OldFiles;
  eraseBackups: boolean;
  acceptEula: boolean;
}

export function changeSoftware(serverId: number, wanted: NewSoftware): Promise<ServerRecord> {
  return invoke<ServerRecord>('change_software', { serverId, wanted });
}

/** Without a server, everything a new one could use. */
export type ContentProvider = 'modrinth' | 'curseforge';

export function searchContent(
  serverId: number | null,
  kind: ContentKind,
  filters: ContentFilters,
  provider: ContentProvider = 'modrinth',
): Promise<SearchPage> {
  return invoke<SearchPage>('search_content', { serverId, kind, filters, provider });
}

export function listContentVersions(
  serverId: number | null,
  kind: ContentKind,
  projectId: string,
): Promise<ContentVersion[]> {
  return invoke<ContentVersion[]>('list_content_versions', { serverId, kind, projectId });
}

export function listWorlds(serverId: number): Promise<WorldInfo[]> {
  return invoke<WorldInfo[]>('list_worlds', { serverId });
}

export function installWorld(serverId: number, path: string, activate: boolean): Promise<string> {
  return invoke<string>('install_world', { serverId, path, activate });
}

export function activateWorld(serverId: number, name: string): Promise<void> {
  return invoke('activate_world', { serverId, name });
}

export function deleteWorld(serverId: number, name: string): Promise<void> {
  return invoke('delete_world', { serverId, name });
}

export function listDatapacks(serverId: number, world: string): Promise<DatapackView[]> {
  return invoke<DatapackView[]>('list_datapacks', { serverId, world });
}

export function installDatapack(serverId: number, world: string, versionId: string, projectId: string): Promise<void> {
  return invoke('install_datapack', { serverId, world, versionId, projectId });
}

export function addDatapacks(serverId: number, world: string, paths: string[]): Promise<number> {
  return invoke<number>('add_datapacks', { serverId, world, paths });
}

export function removeDatapack(serverId: number, world: string, fileName: string): Promise<void> {
  return invoke('remove_datapack', { serverId, world, fileName });
}

/** A world, or packs of Bedrock. Some files have the other of the two inside. */
export function installFromCurseforge(
  serverId: number,
  kind: 'world' | 'addon' | 'texture',
  project: ProjectSummary,
  versionId: string,
  activate: boolean,
): Promise<{ packs: number; world: string | null }> {
  const { projectId, title } = project;
  return invoke('install_from_curseforge', { serverId, kind, projectId, versionId, title, activate });
}

export function installMod(
  serverId: number,
  projectId: string,
  versionId: string | null,
): Promise<string[]> {
  return invoke<string[]>('install_mod', { serverId, projectId, versionId });
}

/** A plugin of the lists for Altay and Endstone. */
export interface ListedPlugin {
  projectId: string;
  title: string;
  repo: string;
  description: string;
  tags: string[];
  iconUrl: string | null;
  stars: number;
  updatedAt: string | null;
  version: string;
  size: number;
}
export const listedPlugins = (serverId: number) => invoke<ListedPlugin[]>('listed_plugins', { serverId });
/** Opens its page on GitHub in the browser. */
export const openListedPlugin = (projectId: string) => invoke<void>('open_listed_plugin', { projectId });

export function soulshaleCatalogue(): Promise<SoulshalePlugin[]> {
  return invoke<SoulshalePlugin[]>('soulshale_catalogue');
}

/** Opens its page on GitHub in the browser. */
export function openSoulshalePlugin(projectId: string): Promise<void> {
  return invoke('open_soulshale_plugin', { projectId });
}

/** Whether the server loads the plugins it has. */
export function soulshalePluginsOn(serverId: number): Promise<boolean> {
  return invoke<boolean>('soulshale_plugins_on', { serverId });
}

export function turnOnSoulshalePlugins(serverId: number): Promise<void> {
  return invoke('turn_on_soulshale_plugins', { serverId });
}

/** Address of the icon of each project that has one. */
export function contentIcons(projectIds: string[]): Promise<Record<string, string>> {
  return invoke<Record<string, string>>('content_icons', { projectIds });
}

export function listInstalledMods(serverId: number): Promise<InstalledModView[]> {
  return invoke<InstalledModView[]>('list_installed_mods', { serverId });
}

export function checkModUpdates(serverId: number): Promise<ModUpdate[]> {
  return invoke<ModUpdate[]>('check_mod_updates', { serverId });
}

export function updateMod(serverId: number, fileName: string): Promise<void> {
  return invoke('update_mod', { serverId, fileName });
}

export interface UpdateReport {
  updated: string[];
  /** The server does not open with them, so they stay as they were. */
  held: string[];
  /** Also as they were: finding out was taking too long. */
  unsure: string[];
  /** It did not open before updating either; nothing was changed. */
  brokenBefore: boolean;
  /** Why it cannot be opened to check; nothing was changed. */
  cannotCheck: string | null;
}

/** Updates, opens the server and takes back what does not let it open. */
export function updateChecked(serverId: number, fileNames: string[], backup: boolean): Promise<UpdateReport> {
  return invoke<UpdateReport>('update_checked', { serverId, fileNames, backup });
}

export function cancelUpdate(serverId: number): Promise<void> {
  return invoke('cancel_update', { serverId });
}

/** What the invitation page would say now. Its address may be an example. */
export interface PageInvitation {
  name: string;
  kind: string;
  version: string;
  mods: string[];
  others: string[];
  map?: boolean;
  java: string | null;
  bedrock: string | null;
}

export function getPage(serverId: number): Promise<{ design: PageDesign | null; invitation: PageInvitation }> {
  return invoke('get_page', { serverId });
}

/** Without a design, the page has the usual look again. */
export function savePage(serverId: number, design: PageDesign | null): Promise<PageDesign | null> {
  return invoke('save_page', { serverId, design });
}

export function addPageImage(serverId: number, data: string): Promise<string> {
  return invoke('add_page_image', { serverId, data });
}

export function pageImage(serverId: number, name: string): Promise<string> {
  return invoke('page_image', { serverId, name });
}

export interface Invitation {
  /** Nothing until it is shared, or without any address. */
  link: string | null;
  /** It always shows what the server has now, while it is on. */
  live: boolean;
  mods: number;
  /** Mods that are not on Modrinth. */
  others: string[];
}

export function getInvitation(serverId: number, address: string | null): Promise<Invitation> {
  return invoke<Invitation>('get_invitation', { serverId, address });
}

export function shareInvitation(serverId: number, shared: boolean): Promise<void> {
  return invoke('share_invitation', { serverId, shared });
}

export function removeMod(serverId: number, fileName: string): Promise<void> {
  return invoke('remove_mod', { serverId, fileName });
}

export function importMrpack(
  serverId: number,
  mrpackPath: string,
): Promise<MrpackOutcome> {
  return invoke<MrpackOutcome>('import_mrpack', { serverId, mrpackPath });
}

export function updateAllMods(serverId: number, fileNames: string[]): Promise<number> {
  return invoke<number>('update_all_mods', { serverId, fileNames });
}

export function setModEnabled(
  serverId: number,
  fileName: string,
  enabled: boolean,
): Promise<void> {
  return invoke('set_mod_enabled', { serverId, fileName, enabled });
}

export function addLocalMods(serverId: number, paths: string[]): Promise<number> {
  return invoke<number>('add_local_mods', { serverId, paths });
}

export function identifyMods(serverId: number): Promise<number> {
  return invoke<number>('identify_mods', { serverId });
}

export function downloadModpack(downloadId: number, versionId: string): Promise<{ path: string; info: PackInfo }> {
  return invoke('download_modpack', { downloadId, versionId });
}

/** Cancels a download, or deletes what was downloaded. */
export function discardModpack(downloadId: number): Promise<void> {
  return invoke('discard_modpack', { downloadId });
}

export function inspectModpack(path: string): Promise<PackInfo> {
  return invoke<PackInfo>('inspect_modpack', { path });
}

export function listFiles(serverId: number, folder: string): Promise<FileEntry[]> {
  return invoke<FileEntry[]>('list_files', { serverId, folder });
}

export function readFile(serverId: number, path: string): Promise<TextFile> {
  return invoke<TextFile>('read_file', { serverId, path });
}

export function writeFile(
  serverId: number,
  path: string,
  text: string,
  revision: string,
): Promise<TextFile> {
  return invoke<TextFile>('write_file', { serverId, path, text, revision });
}

export function createFile(
  serverId: number,
  folder: string,
  name: string,
  isDir: boolean,
): Promise<void> {
  return invoke('create_file', { serverId, folder, name, isDir });
}

export function renameFile(serverId: number, path: string, name: string): Promise<void> {
  return invoke('rename_file', { serverId, path, name });
}

export function deleteFile(serverId: number, path: string): Promise<void> {
  return invoke('delete_file', { serverId, path });
}

export function uploadFiles(serverId: number, folder: string, paths: string[]): Promise<number> {
  return invoke<number>('upload_files', { serverId, folder, paths });
}

export interface TrashItem {
  id: string;
  /** Where it was, from the server folder. */
  path: string;
  isDir: boolean;
  sizeBytes: number;
  /** Seconds since 1970. */
  deletedAt: number;
}

/** From the newest to the oldest. */
export function listTrash(serverId: number): Promise<TrashItem[]> {
  return invoke<TrashItem[]>('list_trash', { serverId });
}

/** Returns where it ended up: its place may be taken. */
export function restoreTrash(serverId: number, id: string): Promise<string> {
  return invoke<string>('restore_trash', { serverId, id });
}

export function deleteTrash(serverId: number, ids: string[]): Promise<void> {
  return invoke('delete_trash', { serverId, ids });
}

export function listConfigFiles(serverId: number): Promise<string[]> {
  return invoke<string[]>('list_config_files', { serverId });
}

export function knownPlayers(serverId: number): Promise<KnownPlayer[]> {
  return invoke<KnownPlayer[]>('known_players', { serverId });
}

export type PlayerAction =
  | 'kick'
  | 'message'
  | 'gameMode'
  | 'banIp'
  | 'teleport'
  | 'heal'
  | 'feed'
  | 'clear'
  | 'kill'
  | 'give'
  | 'levels';

export function playerAction(
  serverId: number,
  action: PlayerAction,
  name: string,
  value: string,
): Promise<void> {
  return invoke('player_action', { serverId, action, name, value });
}

/** Images ready for an `<img>`. */
export interface Skin {
  face: string;
  body: string;
}

/** `null` when the player has none of their own. */
export function playerSkin(name: string, uuid: string | null): Promise<Skin | null> {
  return invoke<Skin | null>('player_skin', { name, uuid });
}

export type GameMode = 'survival' | 'creative' | 'adventure' | 'spectator';

export interface Item {
  slot: number;
  id: string;
  count: number;
  name?: string;
  enchantments?: { id: string; level: number }[];
  damage?: number;
  maxDamage?: number;
  contents?: Item[];
}

export type EquipmentPlace = 'head' | 'chest' | 'legs' | 'feet' | 'offhand';
export type ItemPlace = 'inventory' | 'ender' | EquipmentPlace;

export interface PlayerState {
  /** Milliseconds since 1970, like `firstSeen`. */
  savedAt: number | null;
  firstSeen: number | null;
  health: number;
  food: number;
  level: number;
  levelProgress: number;
  gameMode: GameMode | null;
  dimension: string | null;
  position: [number, number, number] | null;
  selectedSlot: number;
  inventory: Item[];
  equipment: Record<EquipmentPlace, Item | null>;
  enderChest: Item[];
  deeds: {
    playedMinutes: number;
    deaths: number;
    playerKills: number;
    mobKills: number;
    blocksMined: number;
    itemsCrafted: number;
    metres: number;
    jumps: number;
    joined: number;
  } | null;
}

/** `null` if they have never joined. */
export function playerState(serverId: number, name: string, uuid: string): Promise<PlayerState | null> {
  return invoke<PlayerState | null>('player_state', { serverId, name, uuid });
}

export function removePlayerItem(
  serverId: number,
  name: string,
  uuid: string,
  place: ItemPlace,
  slot: number,
  item: string,
): Promise<PlayerState | null> {
  return invoke<PlayerState | null>('remove_player_item', { serverId, name, uuid, place, slot, item });
}

/** Something done to a player. */
export interface Deed {
  /** Seconds since 1970. */
  at: number;
  player: string;
  action: PlayerAction | 'allow' | 'disallow' | 'op' | 'deop' | 'ban' | 'pardon' | 'expired' | 'pardonIp' | 'removeItem';
  detail?: string;
  until?: number;
  /** The phone it was done from. */
  by?: string;
}

/** Newest first. */
export function playerHistory(serverId: number): Promise<Deed[]> {
  return invoke<Deed[]>('player_history', { serverId });
}

export interface ItemLooks {
  names: Record<string, string>;
  /** Data URLs. */
  icons: Record<string, string>;
  enchantments: Record<string, string>;
}

export function itemLooks(serverId: number, items: string[], enchantments: string[]): Promise<ItemLooks> {
  return invoke<ItemLooks>('item_looks', { serverId, items, enchantments });
}

export function itemList(serverId: number): Promise<{ id: string; name: string }[]> {
  return invoke<{ id: string; name: string }[]>('item_list', { serverId });
}

/** Turns any invoke rejection into a readable message in the current language. */
export function errorMessage(error: unknown): string {
  let text = String(error);
  if (typeof error === 'string' && error.trim()) text = tBackend(error);
  else if (error instanceof Error && error.message) text = tBackend(error.message);
  return maskSensitive(text);
}

export interface PublicRegion {
  id: string;
  city: string;
  host: string;
  port: number;
}

/** The addresses of this PC, or of its account, under xero.lol. */
export interface PublicOverview {
  /** `holder` is the server each one leads to, maybe on another device of the account. */
  names: { name: string; region: string; holder?: { here: boolean; device: string; server: string } | null }[];
  regions: PublicRegion[];
  limit: number;
  account: PublicAccount | null;
  /** Whether signing in with Discord is possible. */
  discord: boolean;
  /** This PC in `account.devices`. */
  device: string;
}

export interface PublicAccount {
  username: string;
  devices: { id: string; label: string; added: number }[];
  /** Recovery codes not used yet. */
  codes: number;
  /** The name of the Discord it is linked to. */
  discord: string | null;
  /** An account made with Discord may have none. */
  hasPassword: boolean;
  /** Other devices asking to come in. */
  waiting: { id: string; label: string; number: string }[];
}

/** Why this PC cannot run Mojang's Bedrock server, if it cannot. */
export function officialBedrockProblem(): Promise<string | null> {
  return invoke('official_bedrock_problem');
}

/** A pack of an add-on for Mojang's Bedrock server. */
export interface Addon {
  id: string;
  name: string;
  version: string;
  kind: 'behavior' | 'resource';
  /** Whether the current world uses it. */
  active: boolean;
  projectId: string | null;
  /** What its project is called, when it came from one. */
  project: string | null;
}

export function listAddons(serverId: number): Promise<Addon[]> {
  return invoke('list_addons', { serverId });
}

/** Returns how many packs the files had. */
export function addAddons(serverId: number, paths: string[]): Promise<number> {
  return invoke('add_addons', { serverId, paths });
}

export function setAddonActive(serverId: number, id: string, active: boolean): Promise<void> {
  return invoke('set_addon_active', { serverId, id, active });
}

export function removeAddon(serverId: number, id: string): Promise<void> {
  return invoke('remove_addon', { serverId, id });
}

/** Whether Bedrock players can join a Java server. */
export interface BedrockStatus {
  enabled: boolean;
  port: number | null;
  problem: string | null;
}

export function bedrockStatus(serverId: number): Promise<BedrockStatus> {
  return invoke('bedrock_status', { serverId });
}

export type Repair =
  | { action: 'port'; port: number }
  | { action: 'java'; major: number }
  | { action: 'memory'; ramMb: number }
  | { action: 'disable' | 'repeated' | 'enable'; files: string[] }
  | { action: 'install'; missing: { id: string; projectId: string; title: string }[] }
  | { action: 'update'; file: string; projectId: string; title: string }
  | { action: 'plainStartup' }
  | { action: 'view'; distance: number };

/** What can be done about each problem of the console. Nothing changes yet. */
export function findRepairs(
  serverId: number,
  problems: { id: string; subject: string; java: number; text: string }[],
): Promise<{ id: string; repair: Repair }[]> {
  return invoke('find_repairs', { serverId, problems });
}

export interface HostedServer {
  id: string;
  name: string;
  software: string;
  address: string;
  /** 0 is without limit. */
  memoryMb: number;
  diskMb: number;
}

/** `null` when no key was given yet. */
export function hostingServers(): Promise<HostedServer[] | null> {
  return invoke('hosting_servers');
}

export function hostingConnect(key: string): Promise<HostedServer[]> {
  return invoke('hosting_connect', { key });
}

export function hostingDisconnect(): Promise<void> {
  return invoke('hosting_disconnect');
}

export function hostingCancel(serverId: number): Promise<void> {
  return invoke('hosting_cancel', { serverId });
}

export interface HostingContents {
  names: string[];
  size: number;
  on: boolean;
}

export function hostingContents(target: string): Promise<HostingContents> {
  return invoke('hosting_contents', { target });
}

export type ExistingFiles = 'keep' | 'replace' | 'erase';

/** `kept` is the folder there with what it had, unless it was deleted. */
export function hostingMove(
  serverId: number,
  target: string,
  existing: ExistingFiles,
): Promise<{ server: HostedServer; kept: string | null; open: boolean }> {
  return invoke('hosting_move', { serverId, target, existing });
}

/** Stops the server if it is on, repairs it and starts it. */
export function applyRepair(serverId: number, repair: Repair): Promise<void> {
  return invoke('apply_repair', { serverId, repair });
}

/** Asks whether Geyser or what it needs has something newer. */
export function bedrockHasUpdate(serverId: number): Promise<boolean> {
  return invoke('bedrock_has_update', { serverId });
}

/** Installs what is needed, or updates it. */
export function bedrockEnable(serverId: number): Promise<void> {
  return invoke('bedrock_enable', { serverId });
}

export function bedrockDisable(serverId: number): Promise<void> {
  return invoke('bedrock_disable', { serverId });
}

export interface PublicStatus {
  name: string | null;
  online: boolean;
  bedrock: boolean;
  error: string | null;
  /** Names that other servers of this PC have. */
  used: string[];
}

export type AccountRequest =
  | { kind: 'register' | 'login' | 'ask'; username: string; password: string }
  | { kind: 'recover'; username: string; password: string; code: string }
  | { kind: 'password'; password: string; newPassword: string }
  | { kind: 'codes' | 'delete' | 'discordUnlink'; password: string }
  | { kind: 'decide'; id: string; approve: boolean }
  | { kind: 'unlink'; device: string };

export interface AccountReply {
  codes: string[];
  number: string | null;
  /** A username for whoever has no account with that Discord. */
  suggestion: string | null;
  overview: PublicOverview;
}

export function publicStatus(serverId: number): Promise<PublicStatus> {
  return invoke('public_status', { serverId });
}

export function publicOverview(): Promise<PublicOverview> {
  return invoke('public_overview');
}

/** Milliseconds to each place, the nearest first. */
export function publicMeasure(regions: PublicRegion[]): Promise<[string, number][]> {
  return invoke('public_measure', { regions });
}

export function publicClaim(serverId: number, name: string, region: string): Promise<string> {
  return invoke('public_claim', { serverId, name, region });
}

export function publicRelease(serverId: number): Promise<void> {
  return invoke('public_release', { serverId });
}

/** The server of this PC that has each name. */
export function publicNames(): Promise<Record<string, number>> {
  return invoke('public_names');
}

export function publicCreate(name: string, region: string): Promise<string> {
  return invoke('public_create', { name, region });
}

/** Without a server, the name stays free. */
export function publicAssign(name: string, serverId: number | null): Promise<void> {
  return invoke('public_assign', { name, serverId });
}

export function publicDelete(name: string): Promise<void> {
  return invoke('public_delete', { name });
}

export type FeedbackKind = 'bug' | 'idea' | 'other';
export const FEEDBACK_LEAST = 10;
export const FEEDBACK_MOST = 1500;
export const FEEDBACK_FILES = 4;
export const FEEDBACK_KINDS = ['png', 'jpg', 'jpeg', 'gif', 'webp', 'txt', 'log', 'json', 'yml', 'yaml', 'toml', 'properties', 'cfg', 'conf', 'zip'];

export interface AttachedFile {
  path: string;
  name: string;
  size: number;
}

/** Fails, saying why, when they cannot be sent. */
export function feedbackFiles(paths: string[]): Promise<AttachedFile[]> {
  return invoke<AttachedFile[]>('feedback_files', { paths });
}

export function sendFeedback(kind: FeedbackKind, text: string, language: string, files: string[]): Promise<void> {
  return invoke('send_feedback', { kind, text, language, files });
}

export function publicAccount(request: AccountRequest): Promise<AccountReply> {
  return invoke('public_account', { request });
}

/** What is done after confirming with Discord, in place of the password. */
export type DiscordRequest =
  | { kind: 'enter' | 'unlink' | 'codes' | 'delete' }
  | { kind: 'register'; username: string }
  | { kind: 'link'; password: string }
  | { kind: 'password'; newPassword: string };

/** `page` is what the browser shows at the end. Gives `null` if it was cancelled. */
export function publicDiscord(
  request: DiscordRequest,
  page: { done: string; refused: string; back: string },
): Promise<AccountReply | null> {
  return invoke('public_discord', { request, page });
}

export function publicDiscordCancel(): Promise<void> {
  return invoke('public_discord_cancel');
}

export type PhoneRole = 'view' | 'moderate' | 'admin';

/** A phone allowed to control this PC. */
export interface Phone {
  id: number;
  name: string;
  role: PhoneRole;
  /** Seconds since 1970, like the next one. */
  created: number;
  lastSeen: number | null;
  connected: boolean;
  notices: boolean;
}

/** A new phone waiting for an answer. It shows the same number. */
export interface AskingPhone {
  id: number;
  name: string;
  number: string;
  /** Only when it is a device of somebody with access to some server. */
  guest: { person: string; name: string } | null;
}

export interface PhoneDeed {
  at: number;
  device: string;
  server: string;
  action: string;
  detail: string;
  ok: boolean;
}

export interface RemoteOverview {
  phones: Phone[];
  online: boolean;
  inviting: boolean;
  asking: AskingPhone[];
  log: PhoneDeed[];
  error: string | null;
}

/** The text in the system's clipboard; the web view does not let the page read it. */
export function readClipboard(): Promise<string> {
  return invoke('read_clipboard');
}

export function remoteOverview(): Promise<RemoteOverview> {
  return invoke('remote_overview');
}

/** A link for one phone, good for a short time. The one before stops working. */
export function remoteInvite(): Promise<{ link: string; seconds: number }> {
  return invoke('remote_invite');
}

export function remoteStopInviting(): Promise<void> {
  return invoke('remote_stop_inviting');
}

export function remoteDecide(id: number, role: PhoneRole | null): Promise<void> {
  return invoke('remote_decide', { id, role });
}

export function remoteSetRole(device: number, role: PhoneRole): Promise<void> {
  return invoke('remote_set_role', { device, role });
}

export function remoteRename(device: number, name: string): Promise<void> {
  return invoke('remote_rename', { device, name });
}

export function remoteRemove(device: number): Promise<void> {
  return invoke('remote_remove', { device });
}

export interface Guest {
  server: number;
  /** Their Discord id. */
  person: string;
  /** Known once they answer. */
  name: string | null;
  may: Permission[];
  /** Seconds since 1970, like the rest. */
  until: number | null;
  created: number;
  /** Nothing while our servers do not say it. */
  state: 'pending' | 'accepted' | 'declined' | null;
  connected: boolean;
  devices: { id: number; label: string; created: number; lastSeen: number | null }[];
}

/** An invitation link that nobody has used yet. */
export interface GuestLink {
  id: string;
  address: string;
  may: Permission[];
  until: number | null;
  expires: number;
}

export interface GuestsOverview {
  people: Guest[];
  links: GuestLink[];
  log: { at: number; name: string; action: string; detail: string; ok: boolean }[];
  error: string | null;
}

/** With `sync` it also asks our servers how the invitations are. */
export function guestsOverview(server: number, sync: boolean): Promise<GuestsOverview> {
  return invoke('guests_overview', { server, sync });
}

/** Invites someone, or changes what they may do. */
export function guestSave(server: number, person: string, may: Permission[], until: number | null): Promise<GuestsOverview> {
  return invoke('guest_save', { server, person, may, until });
}

/** Makes a link that lets in the first who opens it. It is the last one of `links`. */
export function guestLink(server: number, may: Permission[], until: number | null): Promise<GuestsOverview> {
  return invoke('guest_link', { server, may, until });
}

export function guestLinkRemove(server: number, id: string): Promise<GuestsOverview> {
  return invoke('guest_link_remove', { server, id });
}

export function guestRemove(server: number, person: string): Promise<GuestsOverview> {
  return invoke('guest_remove', { server, person });
}

export function guestForgetDevice(device: number): Promise<void> {
  return invoke('guest_forget_device', { device });
}

export interface DiscordEvents {
  started: boolean;
  stopped: boolean;
  crashed: boolean;
  joined: boolean;
  left: boolean;
}

/** `connected` is all the interface knows of the webhook's address. */
export interface DiscordStatus {
  connected: boolean;
  events: DiscordEvents;
  error: string | null;
}

/** The messages in the language of the app, with `{server}` and `{player}`. */
export interface DiscordTexts {
  started: string;
  stopped: string;
  crashed: string;
  restarting: string;
  gaveUp: string;
  joined: string;
  left: string;
  test: string;
}

export function discordState(serverId: number): Promise<DiscordStatus> {
  return invoke<DiscordStatus>('discord_state', { serverId });
}

export function discordSave(serverId: number, events: DiscordEvents): Promise<void> {
  return invoke('discord_save', { serverId, events });
}

export function discordTexts(texts: DiscordTexts): Promise<void> {
  return invoke('discord_texts', { texts });
}

export function discordSetAddress(serverId: number, address: string): Promise<void> {
  return invoke('discord_set_address', { serverId, address });
}

export function discordRemoveAddress(serverId: number): Promise<void> {
  return invoke('discord_remove_address', { serverId });
}

export function discordTest(serverId: number): Promise<void> {
  return invoke('discord_test', { serverId });
}

export function duplicateServer(serverId: number, name: string): Promise<ServerRecord> {
  return invoke<ServerRecord>('duplicate_server', { serverId, name });
}

export type MapKind = 'blueMap' | 'dynmap';

export interface NetworkPort {
  /** Its number on the Internet, always the same. */
  public: number;
  /** Where it leads in this PC; nothing while nobody has said it. */
  local: number | null;
  tcp: boolean;
  udp: boolean;
  label: string;
  voice: boolean;
}

export interface Network {
  name: string | null;
  map: { kind: MapKind; port: number; needsConsent: boolean } | null;
  shared: boolean;
  ports: NetworkPort[];
  limit: number;
  /** The voice chat's port, when it is installed. */
  voice: number | null;
}

/** Without `public` it takes a new one. */
export type NetworkPortInput = Omit<NetworkPort, 'public' | 'local'> & { public: number | null; local: number };

export function networkState(serverId: number): Promise<Network> {
  return invoke<Network>('network_state', { serverId });
}

export function networkSavePort(serverId: number, port: NetworkPortInput): Promise<void> {
  return invoke('network_save_port', { serverId, port });
}

export function networkRemovePort(serverId: number, publicPort: number): Promise<void> {
  return invoke('network_remove_port', { serverId, public: publicPort });
}

/** The maps for its kind of server; `fits` when there is one for its version. */
export function networkMaps(serverId: number): Promise<{ kind: MapKind; fits: boolean }[]> {
  return invoke<{ kind: MapKind; fits: boolean }[]>('network_maps', { serverId });
}

export function networkShareMap(serverId: number, install: MapKind | null, consent: boolean): Promise<void> {
  return invoke('network_share_map', { serverId, install, consent });
}

export function networkHideMap(serverId: number): Promise<void> {
  return invoke('network_hide_map', { serverId });
}

export function networkOpenMap(serverId: number, shared: boolean): Promise<void> {
  return invoke('network_open_map', { serverId, shared });
}

export type DiagnosisArea = 'entities' | 'blockEntities' | 'chunks' | 'blockTicks' | 'commands' | 'other';

export type DiagnosisCause =
  | { kind: 'source'; name: string; ms: number }
  | { kind: 'area'; area: DiagnosisArea; ms: number }
  | { kind: 'memory'; percent: number }
  | { kind: 'computer'; others: number };

/** A chunk with many entities; `x` and `z` are blocks. */
export interface DiagnosisCrowd {
  world: string;
  x: number;
  z: number;
  count: number;
  most: [string, number][];
}

export interface DiagnosisReport {
  at: number;
  verdict: 'good' | 'uneven' | 'slow';
  causes: DiagnosisCause[];
  tps: number;
  targetTps: number;
  budget: number;
  median: number;
  p95: number;
  max: number;
  sources: { name: string; ms: number }[];
  areas: { area: DiagnosisArea; ms: number }[];
  entities: number;
  crowds: DiagnosisCrowd[];
  players: number;
}

export interface Diagnosis {
  support: 'ready' | 'install' | 'outdated' | 'unavailable';
  /** Seconds it has been measuring; `null` when it is not. */
  elapsed: number | null;
  seconds: number;
  last: DiagnosisReport | null;
  /** Why the last measure ended without a result. */
  failed: string | null;
}

export function diagnosisState(serverId: number): Promise<Diagnosis> {
  return invoke<Diagnosis>('diagnosis_state', { serverId });
}

export function diagnosisInstall(serverId: number): Promise<void> {
  return invoke<void>('diagnosis_install', { serverId });
}

export function diagnosisRun(serverId: number): Promise<void> {
  return invoke<void>('diagnosis_run', { serverId });
}

/** A server of another device of the same person, as that device tells it. */
export interface FarServer {
  id: number;
  name: string;
  kind: string;
  version: string;
  installed: boolean;
  eula: boolean;
  running: boolean;
  ready: boolean;
  busy: boolean;
  players: string[];
  maxPlayers: number | null;
  startedAt: number | null;
  crashedAt: number | null;
  address: string | null;
  cpu: number | null;
  memoryMb: number | null;
  memoryLimitMb: number | null;
  progress?: string | null;
  problem?: string | null;
}

/** A phone that lets this PC handle its servers, or the PC of whoever shares one. */
export interface FarDevice {
  id: number;
  name: string;
  room: string;
  phase: 'connecting' | 'away' | 'noNetwork' | 'online';
  role: string;
  /** Only from other people: what this person may do in each server. */
  guest?: { server: number; may: Permission[]; until: number | null }[] | null;
  servers: FarServer[];
}

export type FarPlayerAction = 'message' | 'kick' | 'ban' | 'pardon' | 'allow' | 'disallow' | 'op' | 'deop';
export type FarPlayer = Pick<KnownPlayer, 'name' | 'uuid' | 'online' | 'op' | 'whitelisted' | 'banned' | 'lastSeen' | 'playedMinutes'>;
/** What is asked to it: the same that a phone asks a PC. */
export type FarRequest =
  | { do: 'power'; server: number; action: 'start' | 'stop' | 'restart' | 'kill' }
  | { do: 'console' | 'players'; server: number }
  | { do: 'leaveConsole' }
  | { do: 'command'; server: number; text: string }
  | { do: 'player'; server: number; action: FarPlayerAction; name: string; text?: string };

export function farList(): Promise<FarDevice[]> {
  return invoke('far_list');
}

export function farAsk<T = unknown>(device: number, request: FarRequest): Promise<T> {
  return invoke('far_ask', { device, request });
}

/** Tries again now with those that were not there. */
export function farRetry(): Promise<void> {
  return invoke('far_retry');
}

export function farForget(device: number): Promise<void> {
  return invoke('far_forget', { device });
}

/** A server that somebody else shares, or offers to. */
export interface SharedServer {
  id: string;
  /** The name of whoever shares it. */
  host: string;
  room: string;
  server: number;
  name: string;
  kind: string;
  may: Permission[];
  /** Seconds since 1970. */
  until: number | null;
  accepted: boolean;
}
export interface SharedList {
  /** The Discord id of the person of this PC. */
  person: string;
  name: string;
  invitations: SharedServer[];
}

/** `account` is the Discord that the account of this PC is linked to. */
export function sharedList(account: string): Promise<SharedList> {
  return invoke('shared_list', { account });
}

export function sharedAnswer(account: string, id: string, accept: boolean): Promise<SharedList> {
  return invoke('shared_answer', { account, id, accept });
}

export type SharedOffer = Pick<SharedServer, 'host' | 'name' | 'kind' | 'may' | 'until'>;
/** What an invitation link offers, before taking it. */
export function sharedOffer(link: string): Promise<SharedOffer> {
  return invoke('shared_offer', { link });
}

/** Takes it. `sharedEnter` with `taken` is what tells its PC. */
export function sharedTake(account: string, link: string): Promise<SharedList & { taken: string }> {
  return invoke('shared_take', { account, link });
}

/** Ends when its owner lets this PC in; `shared-number` tells what both see. */
export function sharedEnter(account: string, id: string): Promise<void> {
  return invoke('shared_enter', { account, id });
}

export function sharedCancel(): Promise<void> {
  return invoke('shared_cancel');
}
