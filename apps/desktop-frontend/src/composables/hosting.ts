import { ref } from 'vue';

import * as api from '../api';
import { t } from '../i18n';
import { refreshServers } from './servers';
import { runTask } from './tasks';

/** A server on its way to XeroHost, or already there. It goes on without its
 * window, so it is not kept there. */
export interface Moving {
  target: api.HostedServer;
  state: 'moving' | 'done' | 'failed';
  error: string;
  /** Folder there with what it had. */
  kept: string | null;
  /** Whether it was seen to open there. */
  open: boolean;
}
export const moves = ref<Record<number, Moving | undefined>>({});

export async function moveToXeroHost(serverId: number, target: api.HostedServer, existing: api.ExistingFiles): Promise<void> {
  const move: Moving = { target, state: 'moving', error: '', kept: null, open: false };
  moves.value[serverId] = move;
  const title = t('hosting.uploading', { name: target.name });
  await runTask({ serverId, title, done: () => t('hosting.done') }, async () => {
    try {
      const { server, kept, open } = await api.hostingMove(serverId, target.id, existing);
      moves.value[serverId] = { ...move, target: server, kept, open, state: 'done' };
    } catch (error) {
      moves.value[serverId] = { ...move, state: 'failed', error: api.errorMessage(error) };
      throw error;
    }
  });
  await refreshServers();
}
