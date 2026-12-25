import type { TextKey } from './i18n';
import { link, type Server } from './link';

export type Look = 'on' | 'wait' | 'off' | 'bad';

export function statusOf(server: Server): { look: Look; text: TextKey } {
  if (!server.installed && server.busy && link.features >= 3) return { look: 'wait', text: 'status.installing' };
  if (!server.installed && server.problem) return { look: 'bad', text: 'status.notInstalled' };
  if (!server.installed) return { look: 'off', text: 'status.notInstalled' };
  if (server.running && server.ready) return server.busy ? { look: 'wait', text: 'status.busy' } : { look: 'on', text: 'status.running' };
  if (server.running) return { look: 'wait', text: 'status.starting' };
  if (server.busy) return { look: 'wait', text: 'status.busy' };
  if (server.crashedAt) return { look: 'bad', text: 'status.crashed' };
  return { look: 'off', text: 'status.stopped' };
}
