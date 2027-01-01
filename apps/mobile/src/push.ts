/** Notices with the app closed. The PC sends them itself, encrypted. */
import { ref } from 'vue';

import { app, native } from './here';

import { locale, t } from './i18n';
import { ask, link, LOST, Refused } from './link';
import { noticeTexts } from './notices';
import { dropNotices, makeNotices, noticesOf } from './registration';

export type PushState = 'unknown' | 'unsupported' | 'install' | 'blocked' | 'off' | 'on';
export const push = ref<PushState>('unknown');

const isApple = /iPhone|iPad/.test(navigator.userAgent) || (/Mac/.test(navigator.userAgent) && navigator.maxTouchPoints > 1);
export const isInstalled = () => matchMedia('(display-mode: standalone)').matches || (navigator as { standalone?: boolean }).standalone === true;
/** The iPhone app of apps/ios: the system gives it no notices from a page. */
const isIosApp = navigator.userAgent.includes('FogatApp');
/** On an iPhone, notices only exist in the page added to the home screen. */
export const needsInstall = () => isApple && !isIosApp && !isInstalled();

interface Kept {
  allowed: boolean;
  /** Where the PC has to send them, if they are on. */
  to: { endpoint: string; p256dh: string; auth: string } | null;
}
/** In the app they arrive without the page: it leaves ready what they will say. */
export async function tellNotices() {
  const names = link.pcs.length > 1 ? Object.fromEntries(link.pcs.map((one) => [one.room, one.name])) : {};
  await native('here_notice_texts', { texts: { title: t('notices.title'), kinds: noticeTexts(locale.value), names } });
}
async function checkApp() {
  const { room } = link;
  const { allowed, to } = await native<Kept>('here_notices', { room });
  if (room !== link.room) return;
  push.value = to && allowed ? 'on' : 'off';
  // The phone changes the address from time to time.
  if (to && allowed && link.phase === 'online') await ask({ do: 'notices', to });
}
async function turnOnApp() {
  const { room } = link;
  await tellNotices();
  const { allowed, to } = await native<Kept>('here_notices_on', { room, key: link.pushKey });
  if (!allowed || !to) return void (push.value = allowed ? 'unsupported' : 'blocked');
  try {
    if (room !== link.room) throw new Refused(LOST);
    await ask({ do: 'notices', to });
    push.value = 'on';
  } catch (error) {
    await dropNotices(room);
    throw error;
  }
}

/** Each PC has its own: here, those of the one on screen. */
export async function checkPush() {
  if (app) return checkApp().catch(() => undefined);
  if (needsInstall()) push.value = 'install';
  else if (!('PushManager' in window) || !('Notification' in window)) push.value = 'unsupported';
  else if (Notification.permission === 'denied') push.value = 'blocked';
  else {
    const { room } = link;
    const on = await (await noticesOf(room))?.getSubscription();
    if (room === link.room) push.value = on ? 'on' : 'off';
  }
}

function sameKey(subscription: PushSubscription): boolean {
  const key = subscription.options.applicationServerKey;
  if (!key) return true;
  const text = btoa(String.fromCharCode(...new Uint8Array(key))).replaceAll('+', '-').replaceAll('/', '_').replaceAll('=', '');
  return text === link.pushKey;
}

export async function turnOn() {
  if (app) return turnOnApp();
  if ((await Notification.requestPermission()) !== 'granted') return checkPush();
  const { room } = link;
  const all = await makeNotices(room);
  let mine = await all.getSubscription();
  if (mine && !sameKey(mine)) {
    // The PC changed its key.
    await mine.unsubscribe();
    mine = null;
  }
  mine ??= await all.subscribe({ userVisibleOnly: true, applicationServerKey: link.pushKey });
  const { endpoint, keys } = mine.toJSON();
  if (!endpoint || !keys?.p256dh || !keys.auth) return checkPush();
  try {
    // Changed PC meanwhile: this one is not for the new one.
    if (room !== link.room) throw new Refused(LOST);
    await ask({ do: 'notices', to: { endpoint, p256dh: keys.p256dh, auth: keys.auth } });
  } catch (error) {
    await mine.unsubscribe();
    throw error;
  } finally {
    await checkPush();
  }
}

export async function turnOff() {
  const { room } = link;
  await ask({ do: 'notices', to: null });
  await dropNotices(room);
  await checkPush();
}
