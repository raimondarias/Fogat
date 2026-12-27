<script setup lang="ts">
import { CheckIcon, ExternalIcon, PlusIcon, SearchIcon } from '@orbiont/assets';
import { computed, onMounted, ref } from 'vue';

import * as api from '../api';
import type { SoulshaleDownloadKind, SoulshalePlugin } from '../api';
import { run } from '../composables/servers';
import { formatSize, t, tOptional } from '../i18n';
import Notice from './Notice.vue';
import ProjectIcon from './ProjectIcon.vue';
import Select from './Select.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

/** The plugins listed by soulshale.org, filtered and ordered here. */
const props = defineProps<{
  /** Project ids already in the server. */
  installed: string[];
  /** Project being installed. */
  working: string | null;
  locked: boolean;
}>();
const emit = defineEmits<{ install: [listed: SoulshalePlugin, kind: SoulshaleDownloadKind] }>();

const list = ref<SoulshalePlugin[]>([]);
const loading = ref(true);
const error = ref('');

async function load() {
  loading.value = true;
  error.value = '';
  try {
    list.value = await api.soulshaleCatalogue();
  } catch (e) {
    error.value = api.errorMessage(e);
  }
  loading.value = false;
}
onMounted(load);

const ALL = 'all';
const query = ref('');
const category = ref(ALL);
const sort = ref('popular');
/** The known ones are translated; new ones are shown as they come. */
const categoryName = (name: string) => tOptional(`soulshaleCategory.${name}`) ?? name;
const categoryOptions = computed(() => [
  { value: ALL, label: t('content.allCategories') },
  ...[...new Set(list.value.map((one) => one.category))]
    .filter(Boolean)
    .map((value) => ({ value, label: categoryName(value) }))
    .sort((a, b) => a.label.localeCompare(b.label)),
]);
const sortOptions = computed(() => [
  { value: 'popular', label: t('content.sortPopular') },
  { value: 'updated', label: t('browse.sort.updated') },
  { value: 'name', label: t('content.sortName') },
]);

const updated = (one: SoulshalePlugin) => Date.parse(one.updatedAt ?? one.publishedAt ?? '') || 0;
const ORDERS: Record<string, (a: SoulshalePlugin, b: SoulshalePlugin) => number> = {
  popular: (a, b) => b.stars - a.stars,
  updated: (a, b) => updated(b) - updated(a),
  name: (a, b) => a.title.localeCompare(b.title),
};
/** What works on this PC goes first. */
const shown = computed(() => {
  const text = query.value.trim().toLowerCase();
  return list.value
    .filter((one) => category.value === ALL || one.category === category.value)
    .filter((one) => `${one.title} ${one.repo} ${one.description}`.toLowerCase().includes(text))
    .sort((a, b) => Number(!a.downloads.length) - Number(!b.downloads.length) || (ORDERS[sort.value]?.(a, b) ?? 0));
});

const KIND_NAMES = { wasm: 'content.typeWasm', native: 'content.typeNative' } as const;
/** WebAssembly first: it is the one to choose. */
const downloadsOf = (one: SoulshalePlugin) =>
  [...one.downloads].sort((a, b) => Number(b.kind === 'wasm') - Number(a.kind === 'wasm'));
function buttonText(one: SoulshalePlugin, kind: SoulshaleDownloadKind) {
  if (one.downloads.length < 2) return t('content.install');
  return t(kind === 'wasm' ? 'content.installWasm' : 'content.installNative');
}
/** The type that was asked for, to show the progress on its button. */
const asked = ref<SoulshaleDownloadKind | null>(null);
function install(one: SoulshalePlugin, kind: SoulshaleDownloadKind) {
  asked.value = kind;
  emit('install', one, kind);
}
const preparing = (one: SoulshalePlugin, kind: SoulshaleDownloadKind) =>
  props.working === one.projectId && asked.value === kind;
</script>

<template>
  <p class="m-0 mb-3 text-sm text-secondary">{{ t('content.soulshaleSource') }}</p>
  <p v-if="loading" class="text-secondary" role="status">{{ t('common.loading') }}</p>
  <Notice v-else-if="error" kind="error">
    {{ error }}
    <template #actions><Button @click="load">{{ t('common.retry') }}</Button></template>
  </Notice>
  <p v-else-if="!list.length" class="text-secondary">{{ t('content.soulshaleEmpty') }}</p>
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
      <Select v-model="category" class="w-64" :options="categoryOptions" :prefix="t('browse.category')" :aria-label="t('browse.category')" />
      <Select v-model="sort" class="w-60" :options="sortOptions" :prefix="t('browse.sortBy')" :aria-label="t('browse.sortBy')" />
    </div>

    <p v-if="!shown.length" class="text-secondary" role="status">{{ t('content.noResults') }}</p>
    <ul v-else class="m-0 mt-4 flex list-none flex-col gap-3 p-0">
      <li v-for="one in shown" :key="one.projectId" class="panel flex flex-wrap items-start gap-4 !p-4">
        <ProjectIcon :url="one.iconUrl" class="size-20" />
        <div class="min-w-48 flex-1">
          <h3 class="m-0 break-words text-lg font-bold leading-snug text-contrast" dir="auto">{{ one.title }}</h3>
          <button
            type="button"
            class="m-0 inline-flex cursor-pointer items-center gap-1 break-all border-0 bg-transparent p-0 text-start text-sm text-secondary underline hover:text-contrast"
            :aria-label="t('content.openPage', { name: one.title })"
            @click="run(() => api.openSoulshalePlugin(one.projectId))"
          >
            {{ one.repo }} <ExternalIcon class="size-3.5 shrink-0" aria-hidden="true" />
          </button>
          <p class="m-0 mt-1 line-clamp-2 leading-snug" dir="auto">{{ one.description }}</p>
          <ul class="m-0 mt-2 flex list-none flex-wrap items-center gap-2 p-0 text-sm text-secondary">
            <li>{{ t('content.version', { version: one.version }) }}</li>
            <li
              v-for="download in downloadsOf(one)"
              :key="download.kind"
              class="rounded-md bg-surface-4 px-1.5 py-0.5 text-xs font-semibold"
            >
              {{ t(KIND_NAMES[download.kind]) }} · {{ formatSize(download.size) }}
            </li>
          </ul>
          <p v-if="one.downloads.length > 1 && !installed.includes(one.projectId)" class="m-0 mt-2 text-sm text-secondary">
            {{ t('content.wasmRecommended') }}
          </p>
        </div>
        <div class="flex flex-col items-stretch gap-2">
          <Button v-if="installed.includes(one.projectId)" type="outlined" disabled>
            <CheckIcon aria-hidden="true" /> {{ t('content.isInstalled') }}
          </Button>
          <Button v-else-if="!one.downloads.length" type="outlined" disabled>
            {{ t('content.notForPc') }}
          </Button>
          <template v-else>
            <Button
              v-for="(download, index) in downloadsOf(one)"
              :key="download.kind"
              type="outlined"
              :color="index === 0 ? 'brand' : undefined"
              :loading="preparing(one, download.kind)"
              :disabled="locked"
              :aria-label="`${buttonText(one, download.kind)}: ${one.title}`"
              @click="install(one, download.kind)"
            >
              <PlusIcon aria-hidden="true" />
              {{ preparing(one, download.kind) ? t('content.preparing') : buttonText(one, download.kind) }}
            </Button>
          </template>
        </div>
      </li>
    </ul>
  </template>
</template>
