<script setup lang="ts">
import { CheckIcon, ExternalIcon, PlusIcon, SearchIcon } from '@orbiont/assets';
import { computed, onMounted, ref } from 'vue';

import * as api from '../api';
import type { ListedPlugin } from '../api';
import { run } from '../composables/servers';
import { isAltay } from '../composables/serverTabs';
import { formatSize, t } from '../i18n';
import Notice from './Notice.vue';
import ProjectIcon from './ProjectIcon.vue';
import Select from './Select.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

/** The plugins that there are for Altay or Endstone, filtered and ordered here. */
const props = defineProps<{
  serverId: number;
  kind: string;
  /** Project ids already in the server. */
  installed: string[];
  /** Project being installed. */
  working: string | null;
  locked: boolean;
}>();
const emit = defineEmits<{ install: [plugin: ListedPlugin] }>();

const list = ref<ListedPlugin[]>([]);
const loading = ref(true);
const error = ref('');
async function load() {
  loading.value = true;
  error.value = '';
  try {
    list.value = await api.listedPlugins(props.serverId);
  } catch (e) {
    error.value = api.errorMessage(e);
  }
  loading.value = false;
}
onMounted(load);

const ALL = '';
const query = ref('');
const tag = ref(ALL);
const sort = ref('popular');
/** Only the ones that several share: each author writes their own. */
const tagOptions = computed(() => {
  const counts = new Map<string, number>();
  for (const one of list.value.flatMap((plugin) => plugin.tags)) counts.set(one, (counts.get(one) ?? 0) + 1);
  const shared = [...counts].filter(([, count]) => count > 1).map(([name]) => name);
  return [{ value: ALL, label: t('content.allCategories') }, ...shared.sort().map((value) => ({ value, label: value }))];
});
const sortOptions = computed(() => [
  { value: 'popular', label: t('content.sortPopular') },
  { value: 'updated', label: t('browse.sort.updated') },
  { value: 'name', label: t('content.sortName') },
]);
const updated = (one: ListedPlugin) => Date.parse(one.updatedAt ?? '') || 0;
const ORDERS: Record<string, (a: ListedPlugin, b: ListedPlugin) => number> = {
  popular: (a, b) => b.stars - a.stars,
  updated: (a, b) => updated(b) - updated(a),
  name: (a, b) => a.title.localeCompare(b.title),
};
const shown = computed(() => {
  const text = query.value.trim().toLowerCase();
  return list.value
    .filter((one) => tag.value === ALL || one.tags.includes(tag.value))
    .filter((one) => `${one.title} ${one.repo} ${one.description} ${one.tags.join(' ')}`.toLowerCase().includes(text))
    .sort(ORDERS[sort.value]);
});
</script>

<template>
  <p v-if="isAltay(kind)" class="m-0 mb-3 text-sm text-secondary">{{ t('plugins.altaySource') }}</p>
  <Notice v-else kind="warning" class="mb-4">{{ t('plugins.endstoneSource') }}</Notice>
  <p v-if="loading" class="text-secondary" role="status">{{ t('common.loading') }}</p>
  <Notice v-else-if="error" kind="error">
    {{ error }}
    <template #actions><Button @click="load">{{ t('common.retry') }}</Button></template>
  </Notice>
  <template v-else>
    <Input
      v-model="query"
      type="search"
      size="large"
      clearable :clear-label="t('common.clear')"
      :icon="SearchIcon"
      wrapper-class="w-full"
      :aria-label="t('content.searchPlugins')"
      :placeholder="t('content.searchPlugins')"
    />
    <div class="mt-3 flex flex-wrap items-center gap-2">
      <Select v-if="tagOptions.length > 1" v-model="tag" class="w-64" :options="tagOptions" :prefix="t('browse.category')" :aria-label="t('browse.category')" />
      <Select v-model="sort" class="w-60" :options="sortOptions" :prefix="t('browse.sortBy')" :aria-label="t('browse.sortBy')" />
    </div>

    <p v-if="!shown.length" class="text-secondary" role="status">{{ t('content.noResults') }}</p>
    <ul v-else class="m-0 mt-4 flex list-none flex-col gap-3 p-0">
      <li v-for="one in shown" :key="one.projectId" class="panel flex flex-wrap items-start gap-4 !p-4">
        <ProjectIcon :url="one.iconUrl" class="size-14" />
        <div class="min-w-48 flex-1">
          <h3 class="m-0 break-words text-lg font-bold leading-snug text-contrast" dir="auto">{{ one.title }}</h3>
          <button
            type="button"
            class="link-button m-0 max-w-full break-all text-start"
            :aria-label="t('content.openPage', { name: one.title })"
            @click="run(() => api.openListedPlugin(one.projectId))"
          >
            {{ one.repo }} <ExternalIcon class="size-3.5 shrink-0" aria-hidden="true" />
          </button>
          <p v-if="one.description" class="m-0 mt-1 line-clamp-2 leading-snug" dir="auto">{{ one.description }}</p>
          <p class="m-0 mt-2 text-sm text-secondary">{{ t('content.version', { version: one.version }) }} · {{ formatSize(one.size) }}</p>
        </div>
        <Button v-if="installed.includes(one.projectId)" type="outlined" disabled>
          <CheckIcon aria-hidden="true" /> {{ t('content.isInstalled') }}
        </Button>
        <Button
          v-else
          type="outlined"
          color="brand"
          :loading="working === one.projectId"
          :disabled="locked"
          :aria-label="`${t('content.install')}: ${one.title}`"
          @click="emit('install', one)"
        >
          <PlusIcon aria-hidden="true" /> {{ t(working === one.projectId ? 'content.preparing' : 'content.install') }}
        </Button>
      </li>
    </ul>
  </template>
</template>
