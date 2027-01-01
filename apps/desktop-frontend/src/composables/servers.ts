import { listen } from '@tauri-apps/api/event';
import { computed, ref } from 'vue';

import * as api from '../api';
import type { ServerRecord, ServerState } from '../api';
import { t, tn, type TextKey } from '../i18n';
import { toast } from './feedback';

export type Status = 'notInstalled' | 'needsEula' | 'stopped' | 'asleep' | 'starting' | 'running' | 'stopping' | 'installing';

/** What the person asked for and has not finished yet, per server. */
type Action = 'install' | 'start' | 'stop' | 'restart' | 'version' | 'reinstall' | 'software' | 'modpack';

export const servers = ref<ServerRecord[]>([]);
export const states = ref<Record<number, ServerState>>({});
/** The ones of other devices, with their states. Their ids are below zero. */
export const farServers = ref<ServerRecord[]>([]);
let farStates: Record<number, ServerState> = {};
export function setFarServers(list: ServerRecord[], now: Record<number, ServerState>): void {
  farServers.value = list;
  const here = Object.entries(states.value).filter(([id]) => Number(id) > 0);
  farStates = now;
  states.value = { ...Object.fromEntries(here), ...now };
}
export const findServer = (id: number): ServerRecord | undefined =>
  (id < 0 ? farServers : servers).value.find((server) => server.id === id);
export const loaded = ref(false);
export const loadError = ref('');
export const pending = ref<Record<number, Action | undefined>>({});
/** Last line of whatever is being downloaded or installed, per server. */
export const progress = ref<Record<number, string>>({});

export async function refreshStates(): Promise<void> {
  try {
    const list = await api.listServerStates();
    states.value = { ...Object.fromEntries(list.map((state) => [state.id, state])), ...farStates };
    // Created or installed from a phone.
    const known = new Map(servers.value.map((server) => [server.id, server.installed]));
    if (loaded.value && list.some((state) => known.get(state.id) !== state.installed)) servers.value = await api.listServers();
  } catch {
    // The next round tries again; visible errors belong to the first load.
  }
}

export async function refreshServers(): Promise<void> {
  try {
    servers.value = await api.listServers();
    await refreshStates();
    loadError.value = '';
  } catch (error) {
    loadError.value = api.errorMessage(error);
  } finally {
    loaded.value = true;
  }
}

/** Called once by the app shell. */
export async function startServerUpdates(): Promise<void> {
  void refreshServers();
  setInterval(() => void refreshStates(), 2000);
  await listen<{ serverId: number; message: string }>('server-install-progress', ({ payload }) => {
    progress.value[payload.serverId] = payload.message;
  });
  await listen<Parameters<typeof onNotice>[0]>('server-notice', ({ payload }) => onNotice(payload));
  await listen<Parameters<typeof onStorageNotice>[0]>('storage-notice', ({ payload }) => onStorageNotice(payload));
}

function onStorageNotice({ serverId, kind, limitGb }: { serverId: number; kind: 'near' | 'backupSkipped'; limitGb: number }) {
  const name = servers.value.find((server) => server.id === serverId)?.name ?? '';
  toast('error', t(kind === 'near' ? 'storage.nearNotice' : 'storage.backupSkipped', { name, limit: limitGb }));
}

type NoticeKind = 'crashed' | 'restarting' | 'gaveUp' | 'autoStartFailed';

/** Things that happened without anyone asking for them. */
function onNotice({ serverId, notice, error }: { serverId: number; notice: NoticeKind; error: string | null }) {
  const name = servers.value.find((server) => server.id === serverId)?.name ?? '';
  const text = t(`notice.${notice}`, { name });
  toast('error', error ? `${text} ${api.errorMessage(error)}` : text);
  void refreshStates();
}

export function useServer(id: () => number) {
  const record = computed(() => findServer(id()));
  const state = computed<ServerState | undefined>(() => states.value[id()]);
  const status = computed(() => statusOf(id()));
  return { record, state, status };
}

export function statusOf(id: number): Status {
  const state = states.value[id];
  const action = pending.value[id];
  if (action === 'install' || action === 'version' || action === 'reinstall' || action === 'software' || action === 'modpack') return 'installing';
  if (!state?.installed) return state?.busy ? 'installing' : 'notInstalled';
  if (state.running) {
    if (action === 'stop' || action === 'restart') return 'stopping';
    return state.ready ? 'running' : 'starting';
  }
  if (action === 'start') return 'starting';
  if (state.asleep) return 'asleep';
  return state.eula === true ? 'stopped' : 'needsEula';
}

export const statusKey: Record<Status, TextKey> = {
  notInstalled: 'status.notInstalled',
  needsEula: 'status.needsEula',
  stopped: 'status.stopped',
  asleep: 'status.asleep',
  starting: 'status.starting',
  running: 'status.running',
  stopping: 'status.stopping',
  installing: 'status.installing',
};

/** Runs an action showing its error, if any. Returns whether it worked. */
export async function run(
  action: () => Promise<unknown>,
  success?: string,
): Promise<boolean> {
  try {
    await action();
    if (success) toast('success', success);
    return true;
  } catch (error) {
    toast('error', api.errorMessage(error));
    return false;
  }
}

async function track(id: number, name: Action, action: () => Promise<unknown>) {
  pending.value[id] = name;
  delete progress.value[id];
  try {
    return await run(action);
  } finally {
    await refreshServers();
    pending.value[id] = undefined;
    delete progress.value[id];
  }
}

export const install = (id: number) => track(id, 'install', () => api.installServer(id));

/** Installs a new server with whatever was chosen for it. If something fails,
 * its page offers to continue. */
export interface NewServerSetup {
  /** The file of a modpack. */
  pack?: string;
  /** The person's own server.jar. */
  jar?: string;
  /** With Geyser and Floodgate, for Bedrock players. */
  geyser?: boolean;
  eula: boolean;
}
export async function setUp(id: number, options: NewServerSetup): Promise<void> {
  const done = await track(id, 'install', async () => {
    // Bedrock's licence has to be accepted before downloading it.
    if (options.eula) await api.acceptEula(id);
    if (options.jar) await api.useServerJar(id, options.jar, '');
    await api.installServer(id);
    if (options.geyser) await api.bedrockEnable(id);
    if (options.pack) await addModpack(id, options.pack);
  });
  if (done && options.eula) await start(id);
}

async function addModpack(id: number, path: string) {
  const { downloaded } = await api.importMrpack(id, path);
  toast('success', tn('mrpack.done', downloaded));
}
export const installModpack = (id: number, path: string) =>
  track(id, 'modpack', () => addModpack(id, path));
export const start = (id: number) =>
  track(id, 'start', async () => {
    slowStops.value[id] = false;
    await api.startServer(id);
  });
/** Repairs a problem of the console and starts the server again. */
export const repair = (id: number, what: api.Repair) =>
  track(id, 'start', async () => {
    slowStops.value[id] = false;
    await api.applyRepair(id, what);
    toast('success', t('repair.done'));
  });
/** Servers that are still saving after being asked to stop: they can be forced. */
export const slowStops = ref<Record<number, boolean>>({});

export async function stop(id: number): Promise<void> {
  await track(id, 'stop', async () => {
    slowStops.value[id] = !(await api.stopServer(id, false));
  });
}
export const forceStop = (id: number) => track(id, 'stop', () => api.stopServer(id, true));
export const restart = (id: number) => track(id, 'restart', () => api.restartServer(id));
export const changeVersion = (id: number, version: string, keepBackup: boolean) =>
  track(id, 'version', () => api.changeVersion(id, version, keepBackup));

/** Another file for a server with its own server.jar. */
export const replaceJar = async (id: number, path: string, version: string) => {
  if (await track(id, 'version', () => api.useServerJar(id, path, version))) toast('success', t('jar.done'));
};

export const reinstall = async (id: number) => {
  if (await track(id, 'reinstall', () => api.reinstallServer(id))) toast('success', t('reinstall.done'));
};

export const changeSoftware = async (id: number, wanted: api.NewSoftware) => {
  if (await track(id, 'software', () => api.changeSoftware(id, wanted))) toast('success', t('software.done'));
};

export async function copyText(text: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(text);
    toast('success', t('common.copied'));
  } catch {
    toast('error', t('common.copyFailed'));
  }
}
