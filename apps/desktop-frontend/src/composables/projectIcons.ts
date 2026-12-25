import { ref, watch } from 'vue';

import * as api from '../api';

/** Icons already asked for, by project; empty for the ones without one. */
const known = ref<Record<string, string>>({});

/** Icons of the projects in a list, as they arrive. */
export function projectIcons(ids: () => (string | null)[]) {
  watch(ids, async (list) => {
    const missing = [...new Set(list)].filter((id): id is string => id !== null && !(id in known.value));
    if (!missing.length) return;
    try {
      const found = await api.contentIcons(missing);
      known.value = { ...known.value, ...Object.fromEntries(missing.map((id) => [id, found[id] ?? ''])) };
    } catch {
      // Without a connection there is a generic one.
    }
  });
  return known;
}
