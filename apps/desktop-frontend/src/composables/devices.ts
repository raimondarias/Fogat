import { listen } from '@tauri-apps/api/event';
import { computed, ref } from 'vue';

import type { Permission } from '../access';
import * as api from '../api';
import type { FarDevice, FarServer, ServerRecord, ServerState } from '../api';
import { deviceOf, farId, GUESTS, isFar, permissionsOf, serverOf } from '../farCalls';
import { progress, setFarServers } from './servers';

/** The phones of the same person, and the PCs of whoever shares something. */
const all = ref<FarDevice[]>([]);
export const devices = computed(() => all.value.filter((one) => one.id < GUESTS));
export const hosts = computed(() => all.value.filter((one) => one.id >= GUESTS));

function recordOf(device: FarDevice, server: FarServer): ServerRecord {
  const { name, kind, version, installed } = server;
  return { id: farId(device.id, server.id), name, kind, version, installed, ramMb: 0, createdAt: '', dirPath: '', jarName: null, javaMajor: null, variant: null };
}
function stateOf(device: FarDevice, server: FarServer): ServerState {
  const { installed, eula, running, ready, players, startedAt, crashedAt, busy, maxPlayers } = server;
  return {
    ...{ id: farId(device.id, server.id), installed, eula, running, ready, players, startedAt, crashedAt, busy, maxPlayers },
    ...{ asleep: false, checking: false, dirPath: '', port: 0, whitelist: false, tunnelEnabled: false },
  };
}

let reading = false;
let again = false;
async function read() {
  again = true;
  if (reading) return;
  reading = true;
  while (again) {
    again = false;
    all.value = await api.farList().catch(() => all.value);
    const pairs = all.value.flatMap((device) => device.servers.map((server) => ({ device, server })));
    for (const { device, server } of pairs) {
      const id = farId(device.id, server.id);
      if (server.progress) progress.value[id] = server.progress;
      else if (progress.value[id]) delete progress.value[id];
    }
    const now = pairs.map(({ device, server }) => stateOf(device, server));
    setFarServers(pairs.map(({ device, server }) => recordOf(device, server)), Object.fromEntries(now.map((state) => [state.id, state])));
  }
  reading = false;
}

/** Called once by the app shell. */
export async function startDeviceUpdates(): Promise<void> {
  await listen('far-changed', read);
  await read();
}

/** What is different about a server when it is in another device. */
export function useFar(id: () => number) {
  const host = computed(() => (isFar(id()) ? all.value.find((one) => one.id === deviceOf(id())) : undefined));
  const server = computed(() => host.value?.servers.find((one) => one.id === serverOf(id())));
  const online = computed(() => host.value?.phase === 'online');
  return { host, server, online };
}

/** Whether this can be done here. The device that has the server checks it too. */
export function may(id: number, ...what: Permission[]): boolean {
  if (!isFar(id)) return true;
  const host = all.value.find((one) => one.id === deviceOf(id));
  if (!host) return false;
  const grant = host.guest ? (host.guest.find((one) => one.server === serverOf(id)) ?? { may: [] }) : null;
  const granted = permissionsOf(host.role, grant);
  return what.every((one) => granted.includes(one));
}
