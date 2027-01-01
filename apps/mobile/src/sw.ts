/// <reference lib="webworker" />
/** Opens the app without network and shows the notices with it closed. */
import type { NoticeInfo } from './link';
import { noticeText } from './notices';
import { roomOf } from './registration';
import { links, nameOf, read } from './store';

declare const self: ServiceWorkerGlobalScope;
const CACHE = 'fogat-1';
/** The PC whose notices it receives. The one that opens the app has none. */
const room = roomOf(self.registration.scope);

self.addEventListener('install', () => void self.skipWaiting());
self.addEventListener('activate', (event) => event.waitUntil(self.clients.claim()));

self.addEventListener('fetch', (event) => {
  const url = new URL(event.request.url);
  if (event.request.method !== 'GET' || url.origin !== location.origin || url.pathname.startsWith('/relay')) return;
  event.respondWith(serve(event.request, url));
});

async function serve(request: Request, url: URL): Promise<Response> {
  const cache = await caches.open(CACHE);
  // These carry their version in the name: they never change.
  const fixed = url.pathname.startsWith('/assets/');
  const key = request.mode === 'navigate' ? '/' : request;
  if (fixed) {
    const kept = await cache.match(key);
    if (kept) return kept;
  }
  try {
    const fresh = await fetch(request);
    if (fresh.ok) await cache.put(key, fresh.clone());
    return fresh;
  } catch (error) {
    const kept = await cache.match(key);
    if (kept) return kept;
    throw error;
  }
}

self.addEventListener('push', (event) => {
  event.waitUntil(
    (async () => {
      const notice = event.data?.json() as NoticeInfo;
      const lang = (await read<string>('language').catch(() => undefined)) ?? 'en';
      const [title, body] = noticeText(notice, lang);
      const { all } = await links().catch(() => ({ all: [] }));
      const which = all.length > 1 ? all.find((one) => one.room === room) : undefined;
      const from = which && nameOf(which);
      await self.registration.showNotification(title, {
        body: from ? `${from}: ${body}` : body,
        icon: '/icon-192.png',
        lang,
        dir: lang === 'ar' ? 'rtl' : 'ltr',
        tag: `${notice.kind}-${notice.server}`,
      });
    })(),
  );
});

self.addEventListener('notificationclick', (event) => {
  event.notification.close();
  event.waitUntil(
    (async () => {
      const [open] = await self.clients.matchAll({ type: 'window', includeUncontrolled: true });
      if (open) {
        open.postMessage({ room });
        await open.focus();
      } else await self.clients.openWindow(room ? `/#pc=${room}` : '/');
    })(),
  );
});
