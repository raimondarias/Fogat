/**
 * The same panel is a page in the browser and the whole app on Android. There
 * it runs next to the engine: it also has the servers of the phone itself, and
 * what a browser would do (the connection, the notices) is done by the app.
 */
import { ref } from 'vue';

/** What the app gives the page. */
interface Bridge {
  core: {
    invoke: <T>(command: string, args?: Record<string, unknown>) => Promise<T>;
    Channel: new <T>() => { onmessage: (what: T) => void };
  };
  event: { listen: <T>(name: string, tell: (event: { payload: T }) => void) => Promise<() => void> };
}
export const bridge = (window as { __TAURI__?: Bridge }).__TAURI__;
/** This is the Android app, not a page. */
export const app = bridge !== undefined;
/** The place of this phone among the PCs. */
export const HERE = 'here';
/** The servers on screen are the ones of this phone. */
export const inside = ref(false);

/** What the engine does and a PC would not do for a phone. Rejects with a text to show. */
export const native = <T = void>(command: string, args?: Record<string, unknown>): Promise<T> =>
  bridge ? bridge.core.invoke<T>(command, args) : Promise.reject(new Error('closed'));

const opened = new Set<(address: string) => void>();
/** What the app was opened with: the QR of a PC or a notice. */
export function onOpened(tell: (address: string) => void) {
  opened.add(tell);
  return () => void opened.delete(tell);
}
export async function askOpened() {
  const address = app ? await native<string | null>('here_opened').catch(() => null) : null;
  if (address) for (const tell of opened) tell(address);
}

const backs: (() => void)[] = [];
/** Android's "back" goes to whatever was put over the page last. */
export function onBack(go: () => void) {
  backs.push(go);
  return () => void (backs.includes(go) && backs.splice(backs.indexOf(go), 1));
}

/** The page goes under the bars of Android, which say how much they cover. */
async function fit() {
  const [top, bottom] = await native<[number, number]>('here_bars');
  document.documentElement.style.setProperty('--safe-top', `${top}px`);
  document.documentElement.style.setProperty('--safe-bottom', `${bottom}px`);
}
if (app) {
  document.documentElement.classList.add('app');
  Object.assign(window, {
    fogatBack: () => {
      const last = backs.at(-1);
      last?.();
      return !!last;
    },
    fogatOpened: () => void askOpened(),
  });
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
}
