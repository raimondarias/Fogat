/**
 * The Android app can host servers in the phone itself. There this same panel
 * runs inside the app, next to the engine, instead of in the browser: it is for
 * that phone alone, and the PCs stay where they were paired.
 */
import { ref } from 'vue';

/** The way to the engine. Only inside the app. */
interface Bridge {
  core: { invoke: <T>(command: string, args?: Record<string, unknown>) => Promise<T> };
  event: { listen: <T>(name: string, tell: (event: { payload: T }) => void) => Promise<() => void> };
}
export const bridge = (window as { __TAURI__?: Bridge }).__TAURI__;
/** This phone is the one with the servers on screen. */
export const inside = bridge !== undefined;
/** Its place among the PCs. */
export const HERE = 'here';

/** What the engine does and a PC would not do for a phone. Rejects with a text to show. */
export const native = <T = void>(command: string, args?: Record<string, unknown>): Promise<T> =>
  bridge ? bridge.core.invoke<T>(command, args) : Promise.reject(new Error('closed'));

// In the browser, the app says in the address that it can host.
const KEY = 'fogat-host';
const asked = new URLSearchParams(location.search);
if (asked.has('host')) {
  sessionStorage.setItem(KEY, '1');
  history.replaceState(history.state, '', location.pathname + location.hash);
}
export const canHost = !inside && sessionStorage.getItem(KEY) === '1';

export interface Elsewhere {
  room: string;
  name: string;
}
/** From the browser to the app, with what its list of PCs will show. */
export function openHere(pcs: Elsewhere[], language: string) {
  const told = JSON.stringify({ pcs: pcs.slice(0, 20).map(({ room, name }) => ({ room, name: name.slice(0, 60) })), language });
  location.assign(`intent://here?with=${encodeURIComponent(told)}#Intent;scheme=fogat;package=net.xerohost.fogat;end`);
}
/** From the app to the browser: a PC, one more (`add`) or the shared ones (`shared`). */
export const openThere = (to: string): Promise<void> => native('here_panel', { to });

/** The PCs, as the browser told them on coming here. */
export const elsewhere = ref<Elsewhere[]>([]);
/** Reads them. Gives the language that the panel had there. */
export async function hearThere(): Promise<string | undefined> {
  try {
    const told = JSON.parse((await native<string | null>('here_opened')) ?? '{}') as { pcs?: unknown; language?: unknown };
    const pcs = (Array.isArray(told.pcs) ? told.pcs : []) as Partial<Elsewhere>[];
    elsewhere.value = pcs.filter((one): one is Elsewhere => /^[\w-]{1,100}$/.test(String(one?.room)) && typeof one?.name === 'string');
    return typeof told.language === 'string' ? told.language : undefined;
  } catch {
    return undefined;
  }
}

/** The page goes under the bars of Android, which say how much they cover. */
async function fit() {
  const [top, bottom] = await native<[number, number]>('here_bars');
  document.documentElement.style.setProperty('--safe-top', `${top}px`);
  document.documentElement.style.setProperty('--safe-bottom', `${bottom}px`);
}
if (inside) {
  // The licences are read in the browser: here there is no way back from them.
  const LINKS: Record<string, string> = { 'https://aka.ms/MinecraftEULA': 'eula', 'https://go.microsoft.com/fwlink/?LinkId=521839': 'privacy' };
  document.addEventListener('click', (event) => {
    const to = (event.target as Element | null)?.closest?.('a[target="_blank"]')?.getAttribute('href');
    if (!to) return;
    event.preventDefault();
    if (LINKS[to]) void native('open_link', { link: LINKS[to] }).catch(() => undefined);
  });
  const again = () => void fit().catch(() => undefined);
  again();
  // Turned, or with the keyboard open, they are others.
  addEventListener('resize', again);
  document.addEventListener('visibilitychange', () => document.hidden || void hearThere());
}
