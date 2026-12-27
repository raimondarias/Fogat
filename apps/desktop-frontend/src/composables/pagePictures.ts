import { reactive, watch } from 'vue';

import * as api from '../api';
import { SCENES } from '../../../join/invite.js';

const scenes = import.meta.glob<string>('../../../join/scenes/*.png', { eager: true, query: '?url', import: 'default' });

/** The addresses of the pictures of a page, that are read as they are needed. */
export function usePagePictures(serverId: number, needed: () => string[]) {
  const known = reactive<Record<string, string>>(
    Object.fromEntries(SCENES.map((name) => [name, scenes[`../../../join/scenes/${name}.png`] ?? ''])),
  );
  watch(
    needed,
    (names) => {
      for (const name of names) {
        if (!name || name in known) continue;
        known[name] = '';
        api.pageImage(serverId, name).then(
          (url) => (known[name] = url),
          () => delete known[name],
        );
      }
    },
    { immediate: true },
  );
  return known;
}
