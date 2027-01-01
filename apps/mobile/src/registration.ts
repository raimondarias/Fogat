import { app, native } from './here';

/**
 * Browsers allow one subscription to notices per service worker, tied to the
 * key of one PC. So each PC has its own worker, which only receives notices:
 * its scope also tells which PC they come from.
 */
const scope = (room: string) => `/pc/${room}/`;

export const roomOf = (address: string): string | undefined => /\/pc\/([\w-]+)\/$/.exec(address)?.[1];

async function find(room: string): Promise<ServiceWorkerRegistration | undefined> {
  const all = (await navigator.serviceWorker?.getRegistrations()) ?? [];
  return all.find((one) => roomOf(one.scope) === room);
}

export const noticesOf = async (room: string): Promise<PushManager | undefined> => (await find(room))?.pushManager;

export async function makeNotices(room: string): Promise<PushManager> {
  const made = await navigator.serviceWorker.register('/sw.js', { scope: scope(room) });
  const worker = made.active ?? made.waiting ?? made.installing;
  if (worker && worker.state !== 'activated')
    await new Promise<void>((resolve, reject) => {
      worker.addEventListener('statechange', () => {
        if (worker.state === 'activated') resolve();
        else if (worker.state === 'redundant') reject(new Error('The notices could not be prepared.'));
      });
    });
  return made.pushManager;
}

export async function dropNotices(room: string): Promise<void> {
  if (app) return native('here_notices_off', { room });
  const made = await find(room);
  await (await made?.pushManager?.getSubscription())?.unsubscribe().catch(() => false);
  await made?.unregister();
}
