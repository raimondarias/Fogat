import { reactive } from 'vue';

import { morph } from './motion';

export const TABS = ['status', 'console', 'players', 'backups'] as const;
export type Tab = (typeof TABS)[number];
interface Place {
  server: number | null;
  tab: Tab;
}

/** Lives in the history so that the phone's own back button works. */
export const route = reactive<Place>({ server: null, tab: 'status' });
const kept = history.state as Place | null;
if (kept && 'server' in kept) Object.assign(route, kept);
window.addEventListener('popstate', (event: PopStateEvent) => {
  const change = () => void Object.assign(route, (event.state as Place | null) ?? { server: null, tab: 'status' });
  // Going back with a finger, the phone has already moved the page itself.
  if ((event as { hasUAVisualTransition?: boolean }).hasUAVisualTransition) change();
  else morph(change);
});

export function openServer(server: number) {
  morph(() => void Object.assign(route, { server, tab: 'status' }));
  history.pushState({ server, tab: 'status' }, '');
}
export function openTab(tab: Tab) {
  route.tab = tab;
  history.replaceState({ server: route.server, tab }, '');
}
export function goHome() {
  if ((history.state as Place | null)?.server) history.back();
  else Object.assign(route, { server: null, tab: 'status' });
}
