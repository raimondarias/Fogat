<script setup lang="ts">
import { categoryIcons, DownloadIcon, HeartIcon, ListFilterIcon, SearchIcon } from '@orbiont/assets';
import { computed, onMounted, ref, watch } from 'vue';

import * as api from '../api';
import type { ContentKind, ContentVersion, ProjectSummary } from '../api';
import { CATEGORIES, PAGE_SIZES, useBrowse } from '../composables/browse';
import { formatDate, formatNumber, t, type TextKey } from '../i18n';
import FilterGroup from './FilterGroup.vue';
import FilterOption from './FilterOption.vue';
import Notice from './Notice.vue';
import PageButtons from './PageButtons.vue';
import ProjectIcon from './ProjectIcon.vue';
import Select from './Select.vue';
import Switch from './Switch.vue';
import VersionsWindow from './VersionsWindow.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

/** Modrinth with filters, order and pages. Layout adapted from Orbiont's browse tab. */
const props = defineProps<{
  kind: ContentKind;
  /** `null` to look for something for a server that does not exist yet. */
  serverId: number | null;
  serverKind?: string;
  gameVersion?: string;
  /** Project ids already in the server. */
  installed?: string[];
  /** Project being installed. */
  working?: string | null;
  locked?: boolean;
  lockedText?: string;
  actionLabel?: string;
  searchLabel?: string;
}>();
const emit = defineEmits<{ choose: [project: ProjectSummary, version: ContentVersion] }>();

const hideInstalled = ref(false);
const { filters, page, pages, pageSize, results, total, searching, error, search } = useBrowse({
  serverId: () => props.serverId,
  kind: props.kind,
  gameVersion: props.gameVersion ?? null,
  hide: () => (hideInstalled.value ? (props.installed ?? []) : []),
});

const top = ref<HTMLElement | null>(null);
watch(page, () => {
  const area = top.value?.closest('main, [role="dialog"] .overflow-y-auto');
  if (area && top.value) area.scrollTop += top.value.getBoundingClientRect().top - area.getBoundingClientRect().top - 16;
});

const LOADERS: Record<string, string[]> = {
  Paper: ['paper', 'spigot', 'bukkit'],
  Purpur: ['purpur', 'paper', 'spigot', 'bukkit'],
  Quilt: ['quilt', 'fabric'],
};
/** Names of programs, the same in every language. */
const LOADER_NAMES: Record<string, string> = {
  paper: 'Paper',
  spigot: 'Spigot',
  bukkit: 'Bukkit',
  purpur: 'Purpur',
  quilt: 'Quilt',
  fabric: 'Fabric',
  forge: 'Forge',
  neoforge: 'NeoForge',
};
const loaders = computed(() => {
  if (props.kind === 'datapack') return [];
  if (props.serverId === null) return ['fabric', 'neoforge', 'forge', 'quilt'];
  return LOADERS[props.serverKind ?? ''] ?? [];
});
const plugins = computed(() => props.serverKind === 'Paper' || props.serverKind === 'Purpur');
const categories = computed(() => CATEGORIES[props.kind === 'modpack' ? 'modpack' : 'mod']);
const sides = ['serverOnly', 'both'] as const;

const toggle = (list: string[], value: string) =>
  list.includes(value) ? list.filter((other) => other !== value) : [...list, value];

const gameVersions = ref<string[]>([]);
const ANY = 'any';
const versionOptions = computed(() => {
  const own = props.gameVersion;
  return [
    ...(own ? [{ value: own, label: t('browse.ownVersion', { version: own }) }] : []),
    { value: ANY, label: t('browse.anyVersion') },
    ...gameVersions.value.filter((version) => version !== own).map((version) => ({ value: version, label: version })),
  ];
});
const sortOptions = computed(() =>
  api.SORTS.map((sort) => ({ value: sort, label: t(`browse.sort.${sort}`) })),
);
const sizeOptions = PAGE_SIZES.map((size) => ({ value: String(size), label: String(size) }));

const active = computed(
  () =>
    filters.categories.length +
    filters.loaders.length +
    (filters.side ? 1 : 0) +
    (hideInstalled.value ? 1 : 0) +
    (filters.gameVersion !== (props.gameVersion ?? null) ? 1 : 0),
);
function clear() {
  filters.categories = [];
  filters.loaders = [];
  filters.side = null;
  filters.gameVersion = props.gameVersion ?? null;
  hideInstalled.value = false;
}
/** In a small window the filters are behind a button. */
const showFilters = ref(false);
const chosen = ref<ProjectSummary | null>(null);

function choose(version: ContentVersion) {
  if (chosen.value) emit('choose', chosen.value, version);
  chosen.value = null;
}

onMounted(async () => {
  try {
    gameVersions.value = await api.listVersions(props.serverKind ?? 'Vanilla');
  } catch {
    // The server's own version and "any" are still there.
  }
});
</script>

<template>
  <div ref="top" class="flex flex-wrap items-center gap-2">
    <Input
      v-model="filters.query"
      type="search"
      :icon="SearchIcon"
      wrapper-class="min-w-56 flex-1"
      :aria-label="searchLabel ?? t('content.search')"
      :placeholder="searchLabel ?? t('content.search')"
    />
    <slot name="actions" />
  </div>
  <div class="mt-3 flex flex-wrap items-center gap-x-4 gap-y-2">
    <label class="flex items-center gap-2 text-secondary">
      {{ t('browse.sortBy') }}
      <Select v-model="filters.sort" class="w-44" :options="sortOptions" :aria-label="t('browse.sortBy')" />
    </label>
    <label class="flex items-center gap-2 text-secondary">
      {{ t('browse.show') }}
      <Select
        class="w-24"
        :model-value="String(pageSize)"
        :options="sizeOptions"
        :aria-label="t('browse.show')"
        @update:model-value="pageSize = Number($event)"
      />
    </label>
    <Button class="lg:!hidden" :aria-expanded="showFilters" @click="showFilters = !showFilters">
      <ListFilterIcon aria-hidden="true" />
      {{ active ? t('browse.filtersActive', { count: active }) : t('browse.filters') }}
    </Button>
    <PageButtons v-model="page" :count="pages" :label="t('browse.pages')" class="ml-auto" />
  </div>

  <div class="mt-4 flex items-start gap-5 max-lg:flex-col">
    <aside
      class="panel w-60 shrink-0 !px-4 !py-1 max-lg:w-full"
      :class="showFilters ? '' : 'max-lg:hidden'"
      :aria-label="t('browse.filters')"
    >
      <div v-if="installed && kind !== 'modpack'" class="border-0 border-b border-solid border-surface-5 py-3">
        <Switch v-model="hideInstalled" :label="t('browse.hideInstalled')" />
      </div>
      <FilterGroup :title="t('browse.gameVersion')">
        <Select
          :model-value="filters.gameVersion ?? ANY"
          :options="versionOptions"
          :aria-label="t('browse.gameVersion')"
          @update:model-value="filters.gameVersion = $event === ANY ? null : $event"
        />
      </FilterGroup>
      <FilterGroup :title="t('browse.category')" :count="filters.categories.length">
        <div class="flex flex-col gap-0.5 max-lg:grid max-lg:grid-cols-3">
          <FilterOption
            v-for="category in categories"
            :key="category"
            :label="t(`category.${category}` as TextKey)"
            :icon="categoryIcons[category as keyof typeof categoryIcons]"
            :selected="filters.categories.includes(category)"
            @toggle="filters.categories = toggle(filters.categories, category)"
          />
        </div>
      </FilterGroup>
      <FilterGroup v-if="kind !== 'datapack' && !plugins" :title="t('browse.side')" :count="filters.side ? 1 : 0">
        <FilterOption
          v-for="side in sides"
          :key="side"
          :label="t(`browse.side.${side}`)"
          :selected="filters.side === side"
          @toggle="filters.side = filters.side === side ? null : side"
        />
      </FilterGroup>
      <FilterGroup v-if="loaders.length" :title="t('browse.loader')" :count="filters.loaders.length">
        <FilterOption
          v-for="loader in loaders"
          :key="loader"
          :label="LOADER_NAMES[loader] ?? loader"
          :selected="filters.loaders.includes(loader)"
          @toggle="filters.loaders = toggle(filters.loaders, loader)"
        />
      </FilterGroup>
      <div v-if="active" class="py-3">
        <button type="button" class="link-button" @click="clear">{{ t('browse.clear') }}</button>
      </div>
    </aside>

    <div class="min-w-0 flex-1 max-lg:w-full">
      <p v-if="!error" class="m-0 mb-2 text-sm text-secondary" aria-live="polite">
        {{ searching && !results.length ? t('common.loading') : total ? t('browse.total', { count: total.toLocaleString() }) : t('browse.none') }}
      </p>
      <Notice v-if="error" kind="error">
        {{ error }}
        <template #actions><Button @click="search">{{ t('common.retry') }}</Button></template>
      </Notice>
      <ul v-else class="m-0 flex list-none flex-col gap-3 p-0 transition-opacity" :class="searching ? 'opacity-60' : ''" :aria-busy="searching">
        <li v-for="project in results" :key="project.projectId" class="panel flex items-start gap-4 !p-4">
          <ProjectIcon :url="project.iconUrl" class="size-16" />
          <div class="min-w-0 flex-1">
            <h3 class="m-0 break-words text-base font-bold leading-snug text-contrast">
              {{ project.title }}
              <span v-if="project.author" class="text-sm font-medium text-secondary">{{ t('browse.by', { author: project.author }) }}</span>
            </h3>
            <p class="m-0 mt-0.5 line-clamp-2 text-sm leading-snug">{{ project.description }}</p>
            <p class="m-0 mt-2 flex flex-wrap items-center gap-x-4 gap-y-1 text-sm text-secondary">
              <span class="inline-flex items-center gap-1" :title="t('content.downloads', { count: formatNumber(project.downloads) })">
                <DownloadIcon class="size-4" aria-hidden="true" />
                <span class="sr-only">{{ t('browse.sort.downloads') }}</span>{{ formatNumber(project.downloads) }}
              </span>
              <span class="inline-flex items-center gap-1">
                <HeartIcon class="size-4" aria-hidden="true" />
                <span class="sr-only">{{ t('browse.sort.follows') }}</span>{{ formatNumber(project.follows) }}
              </span>
              <span v-if="project.updated">{{ t('browse.updated', { date: formatDate(project.updated) }) }}</span>
            </p>
          </div>
          <div class="flex shrink-0 flex-col items-end gap-1.5">
            <Button
              :type="installed?.includes(project.projectId) ? 'base' : 'colored'"
              :loading="working === project.projectId"
              :disabled="Boolean(working)"
              aria-haspopup="dialog"
              :aria-label="`${actionLabel ?? t('content.install')}: ${project.title}`"
              @click="chosen = project"
            >
              <DownloadIcon aria-hidden="true" />
              {{ working === project.projectId ? t('content.preparing') : (actionLabel ?? t('content.install')) }}
            </Button>
            <span v-if="installed?.includes(project.projectId)" class="text-sm font-semibold text-green">
              {{ t('content.isInstalled') }}
            </span>
          </div>
        </li>
      </ul>
      <PageButtons v-if="!error" v-model="page" :count="pages" :label="t('browse.pagesBottom')" class="mt-5 justify-center" />
    </div>
  </div>

  <VersionsWindow
    v-if="chosen"
    :project="chosen"
    :kind="kind"
    :server-id="serverId"
    :game-version="gameVersion ?? filters.gameVersion"
    :action-label="actionLabel ?? t('content.install')"
    :locked="locked"
    :locked-text="lockedText"
    @close="chosen = null"
    @choose="choose"
  />
</template>
