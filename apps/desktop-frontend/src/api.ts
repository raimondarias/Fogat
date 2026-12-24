import { invoke } from '@tauri-apps/api/core';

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
}

export interface NewServerInput {
  name: string;
  kind: string;
  version: string;
  ramMb: number;
}

export interface Settings {
  language: string;
  theme: string;
  serversDir: string;
  backupsIntervalHours: number;
  backupsLimitMb: number;
}

export interface BackupInfo {
  fileName: string;
  kind: string;
  sizeBytes: number;
  createdAt: string;
}

export interface ProjectSummary {
  projectId: string;
  slug: string;
  title: string;
  description: string;
  iconUrl: string | null;
  downloads: number;
  projectType: string;
}

export interface ModVersionSummary {
  id: string;
  versionNumber: string;
  datePublished: string | null;
  downloads: number;
  fileName: string;
  size: number;
}

export interface InstalledModView {
  fileName: string;
  title: string | null;
  projectId: string | null;
  versionId: string | null;
  sizeBytes: number;
  updateAvailable: boolean;
  latestVersionId: string | null;
  latestVersionNumber: string | null;
}

export interface MrpackOutcome {
  downloaded: number;
  skipped: number;
}

export interface ServerState {
  installed: boolean;
  eula: boolean | null;
  running: boolean;
  dirPath: string;
  jarName: string | null;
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
  'Paper',
  'Purpur',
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

export function listVersions(kind: string): Promise<string[]> {
  return invoke<string[]>('list_versions', { kind });
}

export function ramSuggestion(): Promise<number | null> {
  return invoke<number | null>('ram_suggestion');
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

export function installServer(serverId: number): Promise<ServerRecord> {
  return invoke<ServerRecord>('install_server', { serverId });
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

export function updateServerRam(serverId: number, ramMb: number): Promise<ServerRecord> {
  return invoke<ServerRecord>('update_server_ram', { serverId, ramMb });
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

export function listPlayers(serverId: number, list: PlayerList): Promise<PlayerEntry[]> {
  return invoke<PlayerEntry[]>('list_players', { serverId, list });
}

export function addPlayer(
  serverId: number,
  list: PlayerList,
  name: string,
  reason?: string,
): Promise<PlayerEntry[]> {
  return invoke<PlayerEntry[]>('add_player', {
    serverId,
    list,
    name,
    reason: reason?.trim() ? reason.trim() : null,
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

export function searchMods(query: string): Promise<ProjectSummary[]> {
  return invoke<ProjectSummary[]>('search_mods', { query });
}

export function listModVersions(
  serverId: number,
  projectId: string,
): Promise<ModVersionSummary[]> {
  return invoke<ModVersionSummary[]>('list_mod_versions', { serverId, projectId });
}

export function installMod(
  serverId: number,
  projectId: string,
  versionId: string,
): Promise<string[]> {
  return invoke<string[]>('install_mod', { serverId, projectId, versionId });
}

export function listInstalledMods(serverId: number): Promise<InstalledModView[]> {
  return invoke<InstalledModView[]>('list_installed_mods', { serverId });
}

export function updateMod(serverId: number, fileName: string): Promise<void> {
  return invoke('update_mod', { serverId, fileName });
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

/** Turns any invoke rejection into a readable message for the UI. */
export function errorMessage(error: unknown): string {
  if (typeof error === 'string' && error.trim()) return error;
  if (error instanceof Error && error.message) return error.message;
  return String(error);
}
