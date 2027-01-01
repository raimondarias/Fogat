/**
 * Servers of other devices, for the same pages as the ones of this PC. Each
 * has an id of its own, below zero, and what the pages ask the core about it
 * is written here as the request that its device understands. That device
 * checks again whether this PC may do it.
 */
import { type Permission, PERMISSIONS } from './access.ts';

const EACH = 1_000_000;
/** Devices from here on belong to other people. */
export const GUESTS = 1_000_000;

export const farId = (device: number, server: number): number => -(device * EACH + server);
export const isFar = (id: number | null | undefined): boolean => typeof id === 'number' && id < 0;
export const deviceOf = (id: number): number => Math.floor(-id / EACH);
export const serverOf = (id: number): number => -id % EACH;
export const isShared = (id: number): boolean => isFar(id) && deviceOf(id) >= GUESTS;

/** What it takes from a device of the same person; a guest has each one apart. */
const ROLES = ['view', 'moderate', 'admin'];
const MODERATE: readonly Permission[] = ['power', 'console', 'players'];
export function permissionsOf(role: string, grant?: { may: readonly Permission[] } | null): Permission[] {
  if (grant) return [...grant.may];
  const level = ROLES.indexOf(role);
  return level >= 2 ? [...PERMISSIONS] : level === 1 ? [...MODERATE] : [];
}

type Values = Record<string, unknown>;
type Call = [request: Values, read?: (answer: never) => unknown];

const kindOf = (kind: unknown) => (kind === 'datapack' ? 'datapack' : 'mod');

const CALLS: Record<string, (a: Values) => Call> = {
  start_server: () => [{ do: 'power', action: 'start' }],
  restart_server: () => [{ do: 'power', action: 'restart' }],
  stop_server: (a) => [{ do: 'power', action: a.force ? 'kill' : 'stop' }],
  install_server: () => [{ do: 'installServer', eula: false }],
  accept_eula: () => [{ do: 'acceptEula' }],
  console_history: () => [{ do: 'console' }],
  send_console_command: (a) => [{ do: 'command', text: a.command }],
  set_whitelist: (a) => [{ do: 'whitelist', on: a.enabled }],

  list_backups: () => [{ do: 'backups' }],
  create_backup: () => [{ do: 'createBackup' }],
  restore_backup: (a) => [{ do: 'restoreBackup', file: a.fileName }],
  delete_backup: (a) => [{ do: 'deleteBackup', file: a.fileName }],
  lock_backup: (a) => [{ do: 'lockBackup', file: a.fileName, locked: a.locked }],

  get_properties: () => [{ do: 'properties' }],
  // Only what changes: it starts from the file as it is there.
  save_properties: (a) => [{ do: 'saveProperties', changes: a.propertiesMap }],
  read_gamerules: () => [{ do: 'gamerules' }],
  save_gamerules: (a) => [{ do: 'saveGamerules', changes: a.changes }],
  get_startup: () => [{ do: 'startup' }, readStartup],
  save_startup: (a) => [{ do: 'saveStartup', startup: writeStartup(a.ramMb, a.startup as Values) }],

  list_schedules: () => [{ do: 'tasks' }],
  save_schedule: (a) => [{ do: 'saveTask', id: a.scheduleId, plan: a.plan }],
  delete_schedule: (a) => [{ do: 'deleteTask', id: a.scheduleId }],
  run_schedule: (a) => [{ do: 'runTask', id: a.scheduleId }],

  list_installed_mods: () => [{ do: 'content' }, (all: { installed: unknown }) => all.installed],
  check_mod_updates: () => [{ do: 'contentUpdates' }],
  update_all_mods: (a) => [{ do: 'updateContent', files: a.fileNames }],
  set_mod_enabled: (a) => [{ do: 'enableContent', file: a.fileName, on: a.enabled }],
  remove_mod: (a) => [{ do: 'removeContent', file: a.fileName }],
  install_mod: (a) => [{ do: 'install', project: a.projectId, version: a.versionId }],
  search_content: (a) => {
    const { query, offset } = a.filters as Values;
    return [{ do: 'search', kind: kindOf(a.kind), query, offset }];
  },
  list_content_versions: (a) => [
    { do: 'versions', kind: kindOf(a.kind), project: a.projectId },
    (all: { versions: unknown }) => all.versions,
  ],

  list_worlds: () => [{ do: 'worlds' }],
  activate_world: (a) => [{ do: 'useWorld', world: a.name }],
  delete_world: (a) => [{ do: 'deleteWorld', world: a.name }],
  list_datapacks: (a) => [{ do: 'datapacks', world: a.world }],
  install_datapack: (a) => [{ do: 'installDatapack', world: a.world, version: a.versionId, project: a.projectId }],
  remove_datapack: (a) => [{ do: 'removeDatapack', world: a.world, file: a.fileName }],

  list_files: (a) => [{ do: 'files', folder: a.folder }, (all: { entries: unknown }) => all.entries],
  read_file: (a) => [{ do: 'readFile', path: a.path }],
  write_file: (a) => [
    { do: 'writeFile', path: a.path, text: a.text, revision: a.revision },
    (revision: string) => ({ text: a.text, revision, editable: true }),
  ],
  create_file: (a) => [{ do: 'createFile', folder: a.folder, name: a.name, isFolder: a.isDir }],
  rename_file: (a) => [{ do: 'renameFile', path: a.path, name: a.name }],
  delete_file: (a) => [{ do: 'deleteFile', path: a.path }],
};

/** What is only written where the server is stays empty, and is not sent back. */
function readStartup(there: Values): Values {
  const { hasCustom, totalMb, cores, ...rest } = there;
  return { custom: '', javaArgs: '', serverArgs: '', javaMajor: null, recommendedJava: null, sleepTexts: null, there: { hasCustom, totalMb, cores }, ...rest };
}
function writeStartup(ramMb: unknown, s: Values): Values {
  const texts = s.sleepTexts as { list: string; waking: string; denied: string } | null;
  return {
    ramMb,
    preset: s.preset,
    cpuCores: s.cpuCores,
    reserveRam: s.reserveRam,
    autoStart: s.autoStart,
    restartOnCrash: s.restartOnCrash,
    sleepAfter: s.sleepAfter,
    sleepTexts: texts && [texts.list, texts.waking, texts.denied],
  };
}

export interface FarCall {
  device: number;
  request: Values;
  read: (answer: unknown) => unknown;
}
/** Nothing for what cannot be done from another device. */
export function farCall(command: string, id: number, args: Values): FarCall | null {
  const call = Object.hasOwn(CALLS, command) ? CALLS[command]?.(args) : undefined;
  if (!call) return null;
  const [request, read] = call;
  return {
    device: deviceOf(id),
    request: { ...request, server: serverOf(id) },
    read: (read as ((answer: unknown) => unknown) | undefined) ?? ((answer) => answer),
  };
}
