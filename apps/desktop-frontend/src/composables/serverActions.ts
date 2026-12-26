import { computed, ref } from 'vue';
import { useRouter } from 'vue-router';

import * as api from '../api';
import type { TextKey } from '../i18n';
import { t } from '../i18n';
import { confirm, leaveDiscarding } from './feedback';
import { moves } from './hosting';
import { refreshServers, run, useServer } from './servers';
import { isNative, isSoulshale } from './serverTabs';

/** What can be done with a whole server, from its menu and from its settings. */
export function useServerActions(serverId: () => number) {
  const router = useRouter();
  const { record, state } = useServer(serverId);
  const moving = computed(() => moves.value[serverId()]?.state === 'moving');

  // Why each one cannot be done now; nothing when it can.
  const duplicateBlocked = computed<TextKey | undefined>(() => {
    if (state.value?.running) return 'duplicate.stopFirst';
    if (state.value?.busy) return 'serverMenu.busy';
    return state.value?.installed ? undefined : 'serverMenu.notInstalled';
  });
  const deleteBlocked = computed<TextKey | undefined>(() => {
    if (state.value?.running) return 'serverMenu.stopToDelete';
    return state.value?.busy ? 'serverMenu.busy' : undefined;
  });
  const hostingBlocked = computed<TextKey | undefined>(() => {
    const kind = record.value?.kind;
    if (isNative(kind)) return isSoulshale(kind) ? 'hosting.soulshale' : 'hosting.bedrock';
    if (!state.value?.installed) return 'serverMenu.notInstalled';
    return state.value.busy && !moving.value ? 'serverMenu.busy' : undefined;
  });

  const duplicating = ref(false);
  const hosting = ref(false);
  function openHosting() {
    // The one that ended is only told of once.
    if (!moving.value) moves.value[serverId()] = undefined;
    hosting.value = true;
  }

  async function remove() {
    const current = record.value;
    if (!current) return;
    const id = current.id;
    const hadTunnel = state.value?.tunnelEnabled;
    const { confirmed, option } = await confirm({
      title: t('delete.title', { name: current.name }),
      text: t('delete.text'),
      option: t('delete.files'),
      confirmLabel: t('delete.button'),
      danger: true,
    });
    if (!confirmed) return;
    const done = await run(async () => {
      if (hadTunnel) await api.tunnelDisable(id);
      await api.deleteServer(id, option);
    }, t('delete.done', { name: current.name }));
    if (done) await leaveDiscarding(() => router.push('/'));
    await refreshServers();
  }

  return { record, state, moving, duplicateBlocked, deleteBlocked, hostingBlocked, duplicating, hosting, openHosting, remove };
}

export async function renameServer(serverId: number, name: string): Promise<boolean> {
  const done = await run(() => api.renameServer(serverId, name), t('settings.saved'));
  await refreshServers();
  return done;
}
