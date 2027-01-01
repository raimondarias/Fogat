import { reactive, ref } from 'vue';

import { confirm } from './feedback';
import { t } from './i18n';
import { morph } from './motion';

export const TABS = ['status', 'console', 'players', 'backups', 'manage'] as const;
export type Tab = (typeof TABS)[number];
export const PAGES = ['properties', 'gamerules', 'startup', 'tasks', 'content', 'worlds', 'files', 'address', 'access', 'version'] as const;
/** Inside the last tab. */
export type Page = (typeof PAGES)[number];
interface Place {
  server: number | null;
  tab: Tab;
  page: Page | null;
  /** Where the files page is, and the file open in it. */
  folder: string;
  file: string;
  /** Steps back to the list of servers. */
  depth: number;
}
const HOME: Place = { server: null, tab: 'status', page: null, folder: '', file: '', depth: 0 };

/** Lives in the history so that the phone's own back button works. */
export const route = reactive<Place>({ ...HOME });
const kept = history.state as Place | null;
if (kept && 'depth' in kept) Object.assign(route, kept);

/** There are changes on screen that leaving would lose. */
export const unsaved = ref(false);
async function mayLeave(): Promise<boolean> {
  if (unsaved.value && !(await confirm({ title: t('unsaved.title'), text: t('unsaved.text'), yes: t('unsaved.leave'), danger: true }))) return false;
  unsaved.value = false;
  return true;
}

window.addEventListener('popstate', (event: PopStateEvent) => {
  if (unsaved.value) {
    // The phone has already gone back: it returns here until there is an answer.
    history.pushState({ ...route }, '');
    void mayLeave().then((yes) => yes && history.back());
    return;
  }
  const change = () => void Object.assign(route, HOME, event.state as Place | null);
  // Going back with a finger, the phone has already moved the page itself.
  if ((event as { hasUAVisualTransition?: boolean }).hasUAVisualTransition) change();
  else morph(change);
});

export function openServer(server: number) {
  const place: Place = { ...HOME, server, depth: 1 };
  morph(() => void Object.assign(route, place));
  history.pushState(place, '');
}
export async function openTab(tab: Tab) {
  if (!(await mayLeave())) return;
  Object.assign(route, { tab, page: null, folder: '', file: '' });
  history.replaceState({ ...route }, '');
}
function deeper(to: Partial<Place>) {
  Object.assign(route, to, { depth: route.depth + 1 });
  history.pushState({ ...route }, '');
}
export const openPage = (page: Page) => deeper({ page, folder: '', file: '' });
/** One level at a time, so that going back goes up one. */
export const openFolder = (folder: string) => deeper({ folder });
export const openFile = (file: string) => deeper({ file });
export async function closePage() {
  if (await mayLeave()) history.back();
}
export async function leaveServer() {
  if (await mayLeave()) goHome();
}
/** Without asking: what was on screen no longer exists. */
export function goHome() {
  unsaved.value = false;
  if (route.depth) history.go(-route.depth);
  else Object.assign(route, HOME);
}
