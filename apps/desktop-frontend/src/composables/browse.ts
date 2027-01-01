import { computed, onBeforeUnmount, reactive, ref, watch } from 'vue';

import * as api from '../api';
import { isFar } from '../farCalls';
import type { ContentFilters, ContentKind, ContentProvider, ProjectSummary } from '../api';

export const PAGE_SIZES = [10, 20, 50, 100];
/** Kept while Fogat is open: nobody wants to choose it again on each tab. */
const chosenSize = ref(20);

/** Modrinth's categories; plugins and datapacks use the ones of mods. */
export const CATEGORIES: Record<'mod' | 'modpack', readonly string[]> = {
  mod: [
    'adventure',
    'cursed',
    'decoration',
    'economy',
    'equipment',
    'food',
    'game-mechanics',
    'library',
    'magic',
    'management',
    'minigame',
    'mobs',
    'optimization',
    'social',
    'storage',
    'technology',
    'transportation',
    'utility',
    'worldgen',
  ],
  modpack: [
    'adventure',
    'challenging',
    'combat',
    'kitchen-sink',
    'lightweight',
    'magic',
    'multiplayer',
    'optimization',
    'quests',
    'technology',
  ],
};

/** Search with filters and pages: anything that changes asks again by itself. */
export function useBrowse(options: {
  serverId: () => number | null;
  kind: ContentKind;
  gameVersion: string | null;
  provider: ContentProvider;
  hide: () => string[];
}) {
  const filters = reactive({
    query: '',
    categories: [] as string[],
    loaders: [] as string[],
    gameVersion: options.gameVersion,
    side: null as ContentFilters['side'],
    sort: 'relevance' as ContentFilters['sort'],
  });
  /** Another device has its own size of page. */
  const pageSize = isFar(options.serverId()) ? ref(20) : chosenSize;
  const provider = ref<ContentProvider>(options.provider);
  const page = ref(1);
  const results = ref<ProjectSummary[]>([]);
  const total = ref(0);
  const searching = ref(true);
  const error = ref('');
  const pages = computed(() => Math.ceil(total.value / pageSize.value));
  let last = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;

  async function search() {
    clearTimeout(timer);
    const id = ++last;
    searching.value = true;
    error.value = '';
    try {
      const found = await api.searchContent(
        options.serverId(),
        options.kind,
        {
          ...filters,
          categories: provider.value === 'curseforge' ? [] : filters.categories,
          side: provider.value === 'curseforge' ? null : filters.side,
          hide: provider.value === 'curseforge' ? [] : options.hide(),
          limit: pageSize.value,
          offset: (page.value - 1) * pageSize.value,
        },
        provider.value,
      );
      if (id !== last) return;
      results.value = found.hits;
      total.value = found.total;
    } catch (e) {
      if (id === last) error.value = api.errorMessage(e);
    } finally {
      if (id === last) searching.value = false;
    }
  }

  // A new search starts from its first page.
  const restart = () => {
    if (page.value === 1) void search();
    else page.value = 1;
  };
  watch(
    () => filters.query,
    () => {
      clearTimeout(timer);
      timer = setTimeout(restart, 350);
    },
  );
  watch(
    () => [provider.value, filters.categories, filters.loaders, filters.gameVersion, filters.side, filters.sort, pageSize.value, options.hide().join()],
    restart,
  );
  watch(provider, (source) => {
    if (source !== 'curseforge') return;
    filters.categories = [];
    filters.side = null;
    if (filters.sort === 'follows') filters.sort = 'downloads';
  });
  watch(page, search);
  void search();
  onBeforeUnmount(() => {
    clearTimeout(timer);
    last++;
  });
  return { filters, provider, page, pages, pageSize, results, total, searching, error, search };
}
