import { computed, reactive, watch } from 'vue';

import * as api from '../api';
import type { Skin } from '../api';

type Who = { name: string; uuid: string | null };

/** `null` for the ones without a skin of their own. */
const known = reactive(new Map<string, Skin | null>());
/** Waiting or being asked for. */
const asked = new Set<string>();
const waiting: [string, Who][] = [];
/** When it could not be asked: without internet, it is tried again later. */
const failed = new Map<string, number>();
const AT_ONCE = 4;
const RETRY_MS = 60_000;
let running = 0;

const keyOf = ({ name, uuid }: Who) => uuid || name.toLowerCase();

function next() {
  while (running < AT_ONCE && waiting.length) {
    const [key, { name, uuid }] = waiting.shift()!;
    running++;
    void api
      .playerSkin(name, uuid)
      .then((skin) => known.set(key, skin))
      // There is a letter instead.
      .catch(() => failed.set(key, Date.now()))
      .finally(() => {
        running--;
        asked.delete(key);
        next();
      });
  }
}

function ask(who: Who) {
  const key = keyOf(who);
  if (known.has(key) || asked.has(key) || Date.now() - (failed.get(key) ?? 0) < RETRY_MS) return;
  asked.add(key);
  waiting.push([key, who]);
  next();
}

/** The skin of a player, once it arrives. */
export function useSkin(who: () => Who) {
  watch(() => keyOf(who()), () => ask(who()), { immediate: true });
  return computed(() => known.get(keyOf(who())) ?? null);
}
