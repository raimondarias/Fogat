<script setup lang="ts">
import { categoryIcons, CheckIcon, ClockIcon, DownloadIcon, HeartIcon, ListFilterIcon, PlusIcon, SearchIcon } from '@orbiont/assets';
import { computed, onMounted, ref, watch } from 'vue';

import * as api from '../api';
import type { ContentKind, ContentVersion, ProjectSummary } from '../api';
import { CATEGORIES, PAGE_SIZES, useBrowse } from '../composables/browse';
import { isBedrock, isOnCurseforge } from '../composables/serverTabs';
import { isFar } from '../farCalls';
import { formatDate, formatLocale, formatNumber, t, type TextKey } from '../i18n';
import FilterGroup from './FilterGroup.vue';
import FilterOption from './FilterOption.vue';
import Notice from './Notice.vue';
import PageButtons from './PageButtons.vue';
import ProjectIcon from './ProjectIcon.vue';
import Select from './Select.vue';
import Switch from './Switch.vue';
import TabBar from './TabBar.vue';
import VersionsWindow from './VersionsWindow.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

/** Modrinth and CurseForge with filters, order and pages. Layout adapted from Orbiont's browse tab. */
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
  actionLabel?: string;
  searchLabel?: string;
}>();
const emit = defineEmits<{ choose: [project: ProjectSummary, version: ContentVersion] }>();

/** Neither the worlds nor what is for Bedrock are on Modrinth. */
const onlyCurseforge = ['world', 'addon', 'texture'].includes(props.kind);
/** Its files name the version of the game in another way than the servers. */
const forBedrock = isBedrock(props.serverKind);

const hideInstalled = ref(false);
const { filters, provider, page, pages, pageSize, results, total, searching, error, search } = useBrowse({
  serverId: () => props.serverId,
  kind: props.kind,
  gameVersion: props.gameVersion ?? null,
  provider: onlyCurseforge ? 'curseforge' : 'modrinth',
  hide: () => (hideInstalled.value ? (props.installed ?? []) : []),
});
/** Another device searches by itself for what its server can use. */
const far = isFar(props.serverId);
const providers = computed(() => [
  ...(far ? [{ value: 'modrinth' as const, label: t('browse.sourceModrinth') }] : listed.value),
]);
const listed = computed(() => [
  ...(onlyCurseforge ? [] : [{ value: 'modrinth' as const, label: t('browse.sourceModrinth') }]),
  ...(props.kind === 'plugin' && !isOnCurseforge(props.serverKind) ? [] : [{ value: 'curseforge' as const, label: t('browse.sourceCurseforge') }]),
]);
const fromCurseforge = computed(() => provider.value === 'curseforge');

const top = ref<HTMLElement | null>(null);
watch(page, () => {
  const area = top.value?.closest('main, [role="dialog"] .overflow-y-auto');
  if (area && top.value) area.scrollTop += top.value.getBoundingClientRect().top - area.getBoundingClientRect().top - 16;
});

const LOADERS: Record<string, string[]> = {
  Paper: ['paper', 'spigot', 'bukkit'],
  Purpur: ['purpur', 'paper', 'spigot', 'bukkit'],
  Leaf: ['paper', 'spigot', 'bukkit'],
  Spigot: ['spigot', 'bukkit'],
  Folia: ['folia'],
  Arclight: ['paper', 'spigot', 'bukkit'],
  Sponge: ['sponge'],
  Soulshale: ['paper', 'spigot', 'bukkit'],
  Quilt: ['quilt', 'fabric'],
};
/** Names of programs, the same in every language. */
const LOADER_NAMES: Record<string, string> = {
  paper: 'Paper',
  spigot: 'Spigot',
  bukkit: 'Bukkit',
  purpur: 'Purpur',
  folia: 'Folia',
  sponge: 'Sponge',
  quilt: 'Quilt',
  fabric: 'Fabric',
  forge: 'Forge',
  neoforge: 'NeoForge',
};
const loaders = computed(() => {
  if (onlyCurseforge || props.kind === 'datapack') return [];
  if (props.kind === 'mod' && props.serverKind === 'Arclight') return [];
  if (props.serverId === null) return ['fabric', 'neoforge', 'forge', 'quilt'];
  return LOADERS[props.serverKind ?? ''] ?? [];
});
const categories = computed(() => CATEGORIES[props.kind === 'modpack' ? 'modpack' : 'mod']);
/** What a project says it is, as short labels: what it does first, then its loaders. */
function tagsOf(project: ProjectSummary): string[] {
  const known: readonly string[] = [...CATEGORIES.mod, ...CATEGORIES.modpack];
  const does = [...new Set(project.categories)].filter((name) => known.includes(name));
  const runs = project.categories.filter((name) => name in LOADER_NAMES);
  return [...does.map((name) => t(`category.${name}` as TextKey)), ...runs.map((name) => LOADER_NAMES[name] ?? name)];
}
const TAGS_SHOWN = 4;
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
  api.SORTS.filter((sort) => !(fromCurseforge.value && sort === 'follows')).map((sort) => ({
    value: sort,
    label: t(`browse.sort.${sort}`),
  })),
);
const sizeOptions = PAGE_SIZES.map((size) => ({ value: String(size), label: String(size) }));

const active = computed(
  () =>
    (fromCurseforge.value ? 0 : filters.categories.length) +
    filters.loaders.length +
    (!fromCurseforge.value && filters.side ? 1 : 0) +
    (!fromCurseforge.value && hideInstalled.value ? 1 : 0) +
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
  if (forBedrock) return;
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
      size="large"
      clearable :clear-label="t('common.clear')"
      :icon="SearchIcon"
      wrapper-class="min-w-56 flex-1"
      :aria-label="searchLabel ?? t('common.search')"
      :placeholder="searchLabel ?? t('common.search')"
    />
    <slot name="actions" />
  </div>
  <TabBar
    v-if="providers.length > 1"
    v-model="provider"
    :tabs="providers"
    :label="t('browse.source')"
    class="mt-3 self-start"
    compact
  />
  <div class="mt-3 flex flex-wrap items-center gap-2">
    <Select v-if="!far" v-model="filters.sort" class="w-60" :options="sortOptions" :prefix="t('browse.sortBy')" :aria-label="t('browse.sortBy')" />
    <Select
      v-if="!far"
      class="w-32"
      :model-value="String(pageSize)"
      :options="sizeOptions"
      :prefix="t('browse.show')"
      :aria-label="t('browse.show')"
      @update:model-value="pageSize = Number($event)"
    />
    <Button v-if="!forBedrock && !far" class="lg:!hidden" :aria-expanded="showFilters" @click="showFilters = !showFilters">
      <ListFilterIcon aria-hidden="true" />
      {{ active ? t('browse.filtersActive', { count: active }) : t('browse.filters') }}
    </Button>
    <PageButtons v-model="page" :count="pages" :label="t('browse.pages')" class="ms-auto" />
  </div>

  <div class="mt-4 flex items-start gap-5 max-lg:flex-col">
    <aside
      v-if="!forBedrock && !far"
      class="panel w-60 shrink-0 !px-4 !py-1 max-lg:w-full"
      :class="showFilters ? '' : 'max-lg:hidden'"
      :aria-label="t('browse.filters')"
    >
      <div v-if="installed && kind !== 'modpack' && !fromCurseforge" class="border-0 border-b border-solid border-surface-5 py-3">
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
      <FilterGroup v-if="!fromCurseforge" :title="t('browse.category')" :count="filters.categories.length">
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
      <FilterGroup v-if="kind !== 'datapack' && kind !== 'plugin' && !fromCurseforge" :title="t('browse.side')" :count="filters.side ? 1 : 0">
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
        {{ searching && !results.length ? t('common.loading') : total ? t('browse.total', { count: total.toLocaleString(formatLocale) }) : t('browse.none') }}
      </p>
      <p v-if="kind === 'modpack' && fromCurseforge && !error" class="m-0 mb-3 text-sm text-secondary">{{ t('modpack.serverOnly') }}</p>
      <Notice v-if="error" kind="error">
        {{ error }}
        <template #actions><Button @click="search">{{ t('common.retry') }}</Button></template>
      </Notice>
      <ul v-else class="m-0 flex list-none flex-col gap-3 p-0 transition-opacity" :class="searching ? 'opacity-60' : ''" :aria-busy="searching">
        <li v-for="project in results" :key="project.projectId" class="panel project !p-4">
          <ProjectIcon :url="project.iconUrl" class="project-icon size-20" />
          <div class="project-text min-w-0">
            <h3 class="m-0 break-words text-lg font-bold leading-snug text-contrast">
              <bdi>{{ project.title }}</bdi>
              <span v-if="project.author" class="ms-1.5 text-base font-medium text-secondary">{{ t('browse.by', { author: project.author }) }}</span>
            </h3>
            <p class="m-0 mt-1 line-clamp-2 leading-snug" dir="auto">{{ project.description }}</p>
          </div>
          <Button
            class="project-action justify-self-end"
            type="outlined"
            :color="installed?.includes(project.projectId) ? undefined : 'brand'"
            :loading="working === project.projectId"
            :disabled="Boolean(working)"
            aria-haspopup="dialog"
            :aria-label="`${actionLabel ?? t('content.install')}: ${project.title}`"
            @click="chosen = project"
          >
            <CheckIcon v-if="installed?.includes(project.projectId)" aria-hidden="true" />
            <PlusIcon v-else aria-hidden="true" />
            {{ working === project.projectId ? t('content.preparing') : installed?.includes(project.projectId) ? t('content.isInstalled') : (actionLabel ?? t('content.install')) }}
          </Button>
          <ul v-if="tagsOf(project).length" class="project-tags m-0 flex list-none flex-wrap gap-1 p-0">
            <li v-for="tag in tagsOf(project).slice(0, TAGS_SHOWN)" :key="tag" class="tag">{{ tag }}</li>
            <li v-if="tagsOf(project).length > TAGS_SHOWN" class="tag" :title="tagsOf(project).slice(TAGS_SHOWN).join(', ')">
              +{{ tagsOf(project).length - TAGS_SHOWN }}
            </li>
          </ul>
          <p class="project-stats m-0 flex items-center gap-3 self-end justify-self-end font-medium">
            <span class="inline-flex items-center gap-1.5" :title="t('content.downloads', { count: formatNumber(project.downloads) })">
              <DownloadIcon class="size-icon-sm" aria-hidden="true" />
              <span class="sr-only">{{ t('browse.sort.downloads') }}</span>{{ formatNumber(project.downloads) }}
            </span>
            <span v-if="!fromCurseforge" class="inline-flex items-center gap-1.5">
              <HeartIcon class="size-icon-sm" aria-hidden="true" />
              <span class="sr-only">{{ t('browse.sort.follows') }}</span>{{ formatNumber(project.follows) }}
            </span>
          </p>
          <p v-if="project.updated" class="project-date m-0 flex items-center gap-1.5 justify-self-end text-sm text-secondary">
            <ClockIcon class="size-icon-sm" aria-hidden="true" />{{ t('browse.updated', { date: formatDate(project.updated) }) }}
          </p>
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
    @close="chosen = null"
    @choose="choose"
  />
</template>

<style scoped>
/* Orbiont's list card: what it is on the left, what to do and its numbers on the right. */
.project {
  display: grid;
  grid-template:
    'icon text action' auto
    'icon text stats' 1fr
    'tags tags date' auto / auto minmax(0, 1fr) auto;
  gap: 0.5rem 1rem;
}
.project-icon {
  grid-area: icon;
}
.project-text {
  grid-area: text;
}
.project-action {
  grid-area: action;
}
/* On a light page the chosen color alone is too pale to read. */
:global(:root[data-theme='light'] .project-action) {
  color: color-mix(in srgb, var(--button-color, var(--color-text-primary)) 50%, #000000);
}
.project-stats {
  grid-area: stats;
}
.project-date {
  grid-area: date;
}
.project-tags {
  grid-area: tags;
  align-self: center;
}
.tag {
  border: 1px solid var(--surface-5);
  border-radius: 999px;
  background: var(--surface-4);
  padding: 0.25rem 0.5rem;
  color: var(--color-text-tertiary);
  font-size: 0.8125rem;
  line-height: 1;
}
</style>
