import { computed, ref } from 'vue';

import * as api from '../api';
import type { ContentVersion, PackInfo, ProjectSummary } from '../api';
import { t } from '../i18n';
import { dismissTasksOf, runTask } from './tasks';

/** A modpack being downloaded, or waiting to be used. It outlives the page
 * where it was chosen. */
export interface PackDownload {
  /** Negative, so that it is never the one of a server. */
  id: number;
  /** The server it is for; `null` for a new one. */
  serverId: number | null;
  title: string;
  icon: string | null;
  /** `null` until it is downloaded. */
  file: { path: string; info: PackInfo } | null;
}

export const packs = ref<PackDownload[]>([]);
/** The ones that will become a new server. */
export const newServerPacks = computed(() => packs.value.filter((pack) => pack.serverId === null));

const find = (id: number) => packs.value.find((pack) => pack.id === id);
let lastId = 0;

/** Its file is in use now, or no longer needed. */
export function forgetPack(id: number): void {
  packs.value = packs.value.filter((pack) => pack.id !== id);
  dismissTasksOf(id);
}

/** Cancels the download or deletes what was downloaded. */
export function discardPack(id: number): void {
  forgetPack(id);
  // What is left over is also deleted the next time Fogat opens.
  void api.discardModpack(id).catch(() => undefined);
}

/** Returns the pack once it is ready, or `null` if it failed or was cancelled. */
export async function downloadPack(
  project: ProjectSummary,
  version: ContentVersion,
  serverId: number | null,
  use: { label: string; run: (id: number) => unknown },
): Promise<PackDownload | null> {
  lastId = Math.min(-Date.now(), lastId - 1);
  const id = lastId;
  packs.value.push({ id, serverId, title: project.title, icon: project.iconUrl, file: null });
  const worked = await runTask(
    {
      serverId: id,
      title: project.title,
      icon: project.iconUrl,
      done: () => t('modpack.ready'),
      cancel: () => discardPack(id),
      next: { label: use.label, run: () => use.run(id) },
    },
    async () => {
      const { path, info } = await api.downloadModpack(id, version.id);
      const pack = find(id);
      if (pack) pack.file = { path, info: { ...info, name: info.name || project.title } };
      // Cancelled when it was already ending.
      else await api.discardModpack(id);
    },
  );
  if (!worked) packs.value = packs.value.filter((pack) => pack.id !== id);
  return find(id) ?? null;
}
