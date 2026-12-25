import { listen } from '@tauri-apps/api/event';
import { computed, reactive } from 'vue';

import * as api from '../api';
import { locale, tBackend } from '../i18n';
import { useServer } from './servers';

interface Cache {
  names: Record<string, string>;
  icons: Record<string, string>;
  enchantments: Record<string, string>;
  /** Every item of the version, once asked for. */
  list: { id: string; name: string }[] | null;
  busy: boolean;
  error: string;
}

/** By server, version and language. */
const caches = reactive(new Map<string, Cache>());
/** What is still to be asked for, by the same key. */
const queues = new Map<string, Queue>();
interface Queue {
  serverId: number;
  items: Set<string>;
  enchantments: Set<string>;
  /** Already answered or in the queue. */
  asked: Set<string>;
  list: boolean;
  running: boolean;
}

/** The first download, by server. */
const progress = reactive<Record<number, string>>({});
void listen<{ serverId: number; message: string }>('items-progress', ({ payload }) => {
  progress[payload.serverId] = payload.message;
});

const MOST = 500;

function entry(key: string, serverId: number): [Cache, Queue] {
  let cache = caches.get(key);
  let queue = queues.get(key);
  if (!cache || !queue) {
    caches.set(key, { names: {}, icons: {}, enchantments: {}, list: null, busy: false, error: '' });
    cache = caches.get(key)!;
    queue = { serverId, items: new Set(), enchantments: new Set(), asked: new Set(), list: false, running: false };
    queues.set(key, queue);
  }
  return [cache, queue];
}

/** One request at a time, with everything that piled up. */
async function flush(cache: Cache, queue: Queue) {
  if (queue.running || cache.error) return;
  queue.running = true;
  // Lets the ids asked for in the same turn go together.
  await Promise.resolve();
  while (queue.list || queue.items.size || queue.enchantments.size) {
    cache.busy = true;
    delete progress[queue.serverId];
    const items = [...queue.items].slice(0, MOST);
    const enchantments = [...queue.enchantments].slice(0, MOST);
    try {
      if (queue.list) {
        cache.list = await api.itemList(queue.serverId);
        queue.list = false;
      }
      if (items.length || enchantments.length) {
        const found = await api.itemLooks(queue.serverId, items, enchantments);
        Object.assign(cache.names, found.names);
        Object.assign(cache.icons, found.icons);
        Object.assign(cache.enchantments, found.enchantments);
        for (const id of items) queue.items.delete(id);
        for (const id of enchantments) queue.enchantments.delete(id);
      }
    } catch (error) {
      cache.error = api.errorMessage(error);
      break;
    }
  }
  cache.busy = false;
  queue.running = false;
}

/** `minecraft:diamond_sword` → `diamond sword`. */
export const plainId = (id: string) => id.replace(/^[^:]*:/, '').replaceAll('_', ' ');

/** Names and pictures of the items of a server, as they are needed. */
export function useItems(serverId: () => number) {
  const { record } = useServer(serverId);
  const key = computed(() => `${serverId()}|${record.value?.version}|${locale.value}`);
  const current = () => entry(key.value, serverId());

  function need(items: string[], enchantments: string[] = []) {
    const [cache, queue] = current();
    for (const [ids, wanted, kind] of [
      [items, queue.items, 'i'],
      [enchantments, queue.enchantments, 'e'],
    ] as const) {
      for (const id of ids) {
        if (queue.asked.has(kind + id)) continue;
        queue.asked.add(kind + id);
        wanted.add(id);
      }
    }
    void flush(cache, queue);
  }
  function needList() {
    const [cache, queue] = current();
    if (cache.list) return;
    queue.list = true;
    void flush(cache, queue);
  }
  function retry() {
    const [cache, queue] = current();
    cache.error = '';
    void flush(cache, queue);
  }

  const cache = computed(() => caches.get(key.value));
  return {
    need,
    needList,
    retry,
    list: computed(() => cache.value?.list ?? null),
    icon: (id: string) => cache.value?.icons[id],
    name: (id: string) => cache.value?.names[id] ?? plainId(id),
    enchantment: (id: string) => cache.value?.enchantments[id] ?? plainId(id),
    busy: computed(() => cache.value?.busy ?? false),
    error: computed(() => cache.value?.error ?? ''),
    /** Only while something is being downloaded. */
    progress: computed(() => {
      const message = cache.value?.busy ? progress[serverId()] : undefined;
      if (!message) return null;
      const percent = /(\d+)\s*%/.exec(message)?.[1];
      return { text: tBackend(message), percent: percent ? Number(percent) : null };
    }),
  };
}
