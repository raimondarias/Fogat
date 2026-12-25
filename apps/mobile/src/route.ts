import { reactive } from 'vue';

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
window.addEventListener('popstate', ({ state }: PopStateEvent) => Object.assign(route, (state as Place | null) ?? { server: null, tab: 'status' }));

export function openServer(server: number) {
  Object.assign(route, { server, tab: 'status' });
  history.pushState({ ...route }, '');
}
export function openTab(tab: Tab) {
  route.tab = tab;
  history.replaceState({ ...route }, '');
}
export function goHome() {
  if ((history.state as Place | null)?.server) history.back();
  else Object.assign(route, { server: null, tab: 'status' });
}
