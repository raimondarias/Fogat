import { listen } from '@tauri-apps/api/event';
import { ref } from 'vue';

import * as api from '../api';
import { t } from '../i18n';
import { confirm } from './feedback';
import { servers, states } from './servers';

const EVERY = 6 * 60 * 60 * 1000;

/** A newer Fogat than this one. */
export const newVersion = ref<api.NewVersion | null>(null);
export const checking = ref(false);
/** What the update is doing; `null` while there is none. */
export const updating = ref<api.UpdateStep | null>(null);

/** Looks on its own from time to time; without connection it says nothing. */
export async function watchUpdates(): Promise<void> {
  await listen<api.UpdateStep>('app-update', ({ payload }) => {
    if (updating.value) updating.value = payload;
  });
  // A version under development has nothing to compare with.
  if (import.meta.env.DEV) return;
  const look = async () => {
    if (updating.value) return;
    newVersion.value = await api.findUpdate().catch(() => newVersion.value);
  };
  setInterval(() => void look(), EVERY);
  await look();
}

export async function checkUpdates(): Promise<void> {
  checking.value = true;
  try {
    newVersion.value = await api.findUpdate();
  } finally {
    checking.value = false;
  }
}

/** Only comes back if it fails or is not confirmed: Fogat opens again. */
export async function installUpdate(): Promise<void> {
  if (!newVersion.value || updating.value) return;
  const running = servers.value.filter((server) => states.value[server.id]?.running).length;
  const { confirmed } = await confirm({
    title: t('updates.confirmTitle', { version: newVersion.value.version }),
    text: running ? t('updates.confirmRunning') : t('updates.confirmText'),
    confirmLabel: t('updates.install'),
  });
  if (!confirmed) return;
  updating.value = { step: 'downloading', percent: null };
  try {
    await api.installUpdate();
  } finally {
    updating.value = null;
  }
}
