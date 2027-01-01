import { listen } from '@tauri-apps/api/event';
import { computed, ref } from 'vue';

import * as api from '../api';
import type { FarDevice, FarServer } from '../api';
import type { Status } from './servers';
import { run } from './servers';

/** The phones of the same person whose servers are handled from here. */
export const devices = ref<FarDevice[]>([]);
/** What was asked and has not finished yet, by device and server. */
const asked = ref<Record<string, 'start' | 'stop' | 'restart' | undefined>>({});
const placeOf = (device: number, server: number) => `${device}/${server}`;

let reading = false;
let again = false;
async function read() {
  again = true;
  if (reading) return;
  reading = true;
  while (again) {
    again = false;
    devices.value = await api.farList().catch(() => devices.value);
  }
  reading = false;
}

/** Called once by the app shell. */
export async function startDeviceUpdates(): Promise<void> {
  await listen('far-changed', read);
  await read();
}

/** In the words of the servers of this PC, to show them in the same way. */
export function farStatus(device: number, server: FarServer): Status {
  const doing = asked.value[placeOf(device, server.id)];
  if (!server.installed) return server.busy ? 'installing' : 'notInstalled';
  if (server.running) {
    if (doing === 'stop' || doing === 'restart') return 'stopping';
    return server.ready ? 'running' : 'starting';
  }
  if (doing === 'start') return 'starting';
  return server.eula ? 'stopped' : 'needsEula';
}

export async function farPower(device: number, server: number, action: 'start' | 'stop' | 'restart' | 'kill') {
  const place = placeOf(device, server);
  asked.value[place] = action === 'kill' ? 'stop' : action;
  await run(() => api.farAsk(device, { do: 'power', server, action }));
  asked.value[place] = undefined;
}

export function useFarServer(device: () => number, server: () => number) {
  const host = computed(() => devices.value.find((one) => one.id === device()));
  const record = computed(() => host.value?.servers.find((one) => one.id === server()));
  const status = computed(() => record.value && farStatus(device(), record.value));
  const online = computed(() => host.value?.phase === 'online');
  return { host, record, status, online };
}
