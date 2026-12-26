<script setup lang="ts">
import {
  CheckCircleIcon,
  DownloadIcon,
  PackageClosedIcon,
  PlusIcon,
  RefreshCwIcon,
  SearchIcon,
  SparklesIcon,
  TrashIcon,
} from '@orbiont/assets';
import { open } from '@tauri-apps/plugin-dialog';
import { computed, onMounted, ref, watch } from 'vue';

import * as api from '../../api';
import type { ContentVersion, InstalledModView, ProjectSummary } from '../../api';
import ContentBrowser from '../../components/ContentBrowser.vue';
import ModpackBrowser from '../../components/ModpackBrowser.vue';
import ProjectIcon from '../../components/ProjectIcon.vue';
import StopFirst from '../../components/StopFirst.vue';
import Toggle from '../../components/Toggle.vue';
import TabBar from '../../components/TabBar.vue';
import { confirm } from '../../composables/feedback';
import { installModpack, refreshStates, run, useServer } from '../../composables/servers';
import { isSoulshale } from '../../composables/serverTabs';
import { projectIcons } from '../../composables/projectIcons';
import { runTask } from '../../composables/tasks';
import { formatSize, t, tn } from '../../i18n';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

const props = defineProps<{ serverId: number }>();
const { record, state } = useServer(() => props.serverId);

type Section = 'installed' | 'browse' | 'modpack';
const section = ref<Section>('installed');
const installed = ref<InstalledModView[]>([]);
const icons = projectIcons(() => installed.value.map((item) => item.projectId));
const updates = ref<Record<string, string>>({});
const loading = ref(true);
/** Project or file being worked on; only one change at a time. */
const working = ref<string | null>(null);

const vanilla = computed(() => record.value?.kind === 'Vanilla');
const soulshale = computed(() => isSoulshale(record.value?.kind));
const plugins = computed(() => record.value?.kind === 'Paper' || record.value?.kind === 'Purpur');
const locked = computed(
  () => Boolean(state.value?.running || state.value?.busy) || working.value !== null,
);
const sections = computed(() => [
  { value: 'installed' as Section, label: t('content.installed'), count: installed.value.length, icon: CheckCircleIcon },
  { value: 'browse' as Section, label: t('content.browse'), icon: SearchIcon },
  ...(plugins.value ? [] : [{ value: 'modpack' as Section, label: t('content.modpack'), icon: PackageClosedIcon }]),
]);
const installedProjects = computed(() => installed.value.flatMap((item) => item.projectId ?? []));

async function loadInstalled() {
  await run(async () => {
    installed.value = await api.listInstalledMods(props.serverId);
  });
  loading.value = false;
  try {
    const found = await api.checkModUpdates(props.serverId);
    updates.value = Object.fromEntries(found.map((u) => [u.fileName, u.versionNumber]));
  } catch {
    // Without a connection the list is still useful.
  }
}

const iconOf = (item: InstalledModView) => icons.value[item.projectId ?? ''] ?? null;
const nameOf = (item: InstalledModView) => item.title ?? item.fileName.replace(/\.disabled$/i, '');

async function change(key: string, action: () => Promise<boolean>) {
  working.value = key;
  await action();
  working.value = null;
  void refreshStates();
  void loadInstalled();
}
/** A change that takes a while, with its progress in a corner. */
const task = (
  key: string,
  shown: { title: string; icon?: string | null; done: () => string },
  action: () => Promise<unknown>,
) => change(key, () => runTask({ serverId: props.serverId, ...shown }, action));

async function remove(item: InstalledModView) {
  const name = nameOf(item);
  const { confirmed } = await confirm({
    title: t('content.removeTitle', { name }),
    text: t('content.removeText'),
    confirmLabel: t('content.remove'),
    danger: true,
  });
  if (!confirmed) return;
  await task(
    item.fileName,
    { title: name, icon: iconOf(item), done: () => t('content.removed', { name }) },
    () => api.removeMod(props.serverId, item.fileName),
  );
}

const update = (item: InstalledModView) =>
  task(
    item.fileName,
    { title: nameOf(item), icon: iconOf(item), done: () => t('content.updated', { name: nameOf(item) }) },
    () => api.updateMod(props.serverId, item.fileName),
  );

const installProject = (project: ProjectSummary, version: ContentVersion) =>
  task(
    project.projectId,
    {
      title: project.title,
      icon: project.iconUrl,
      done: () => t('content.installedOk', { name: project.title }),
    },
    () => api.installMod(props.serverId, project.projectId, version.id),
  );

async function importModpack(path: string) {
  // The installation screen covers this page until it ends.
  if (await installModpack(props.serverId, path)) section.value = 'installed';
  await loadInstalled();
}

// Installed: everything at once
const updatable = computed(() => installed.value.filter((item) => updates.value[item.fileName]));
const unknown = computed(() => installed.value.filter((item) => !item.projectId).length);
const filter = ref('');
const shown = computed(() => {
  const text = filter.value.trim().toLowerCase();
  return installed.value.filter((item) =>
    `${item.title ?? ''} ${item.fileName}`.toLowerCase().includes(text),
  );
});

async function updateAll() {
  let count = 0;
  const names = updatable.value.map((item) => item.fileName);
  await task(
    'all',
    { title: t('content.updateAll', { count: names.length }), done: () => tn('content.updatedAll', count) },
    async () => (count = await api.updateAllMods(props.serverId, names)),
  );
}

async function addFiles() {
  const picked = await open({
    multiple: true,
    title: t('content.addFile'),
    filters: [{ name: '.jar', extensions: ['jar'] }],
  });
  const paths = typeof picked === 'string' ? [picked] : (picked ?? []);
  if (!paths.length) return;
  await task(
    'add',
    { title: t('content.addFile'), done: () => tn('content.added', paths.length) },
    () => api.addLocalMods(props.serverId, paths),
  );
}

async function identify() {
  let count = 0;
  await task(
    'identify',
    { title: t('content.identify'), done: () => tn('content.identified', count) },
    async () => (count = await api.identifyMods(props.serverId)),
  );
}

// Something started here may end after leaving and coming back.
watch(
  () => state.value?.busy,
  (busy) => {
    if (!busy && !working.value) void loadInstalled();
  },
);
onMounted(loadInstalled);
</script>

<template>
  <div v-if="vanilla || soulshale" class="max-w-xl">
    <h2 class="panel-title">{{ t(soulshale ? 'content.soulshaleTitle' : 'content.vanillaTitle') }}</h2>
    <p class="m-0 mt-1 leading-relaxed text-secondary">{{ t(soulshale ? 'content.soulshaleText' : 'content.vanillaText') }}</p>
  </div>

  <template v-else>
    <StopFirst v-if="state?.running" :server-id="serverId" :text="t('content.stopFirst')" class="mb-5" />
    <TabBar v-model="section" :tabs="sections" :label="t('content.label')" class="mb-4 self-start" />

    <!-- Installed -->
    <template v-if="section === 'installed'">
      <p v-if="loading" class="text-secondary">{{ t('common.loading') }}</p>
      <div v-else-if="!installed.length" class="panel">
        <h2 class="panel-title">{{ t('content.emptyTitle') }}</h2>
        <p class="m-0 mt-1 text-secondary">{{ t('content.emptyText') }}</p>
        <Button type="colored" class="mt-4" @click="section = 'browse'">
          <SearchIcon aria-hidden="true" /> {{ t('content.browse') }}
        </Button>
        <Button class="ml-2 mt-4" :disabled="locked" @click="addFiles">
          <PlusIcon aria-hidden="true" /> {{ t('content.addFile') }}
        </Button>
      </div>
      <div v-if="!loading && installed.length" class="flex flex-wrap items-center gap-2">
        <Input
          v-model="filter"
          type="search" clearable :clear-label="t('common.clear')"
          :icon="SearchIcon"
          wrapper-class="min-w-48 flex-1"
          :aria-label="t('content.filter')"
          :placeholder="t('content.filter')"
        />
        <Button v-if="updatable.length" type="colored" :loading="working === 'all'" :disabled="locked" @click="updateAll">
          <RefreshCwIcon aria-hidden="true" /> {{ t('content.updateAll', { count: updatable.length }) }}
        </Button>
        <Button v-if="unknown" :loading="working === 'identify'" :disabled="locked" :title="t('content.identifyHint')" @click="identify">
          <SparklesIcon aria-hidden="true" /> {{ t('content.identify') }}
        </Button>
        <Button :loading="working === 'add'" :disabled="locked" @click="addFiles">
          <PlusIcon aria-hidden="true" /> {{ t('content.addFile') }}
        </Button>
      </div>
      <p v-if="installed.length && !shown.length" class="text-secondary">{{ t('content.noResults') }}</p>
      <ul v-if="shown.length" class="panel m-0 mt-3 list-none !py-2">
        <li v-for="item in shown" :key="item.fileName" class="row">
          <Toggle
            :model-value="item.enabled"
            :label="t('content.enable', { name: item.title ?? item.fileName })"
            :disabled="locked"
            @update:model-value="
              change(item.fileName, () => run(() => api.setModEnabled(serverId, item.fileName, $event)))
            "
          />
          <ProjectIcon :url="iconOf(item)" class="size-11" :class="item.enabled ? '' : 'opacity-50'" />
          <span class="min-w-48 flex-1">
            <span class="block break-words font-semibold" :class="item.enabled ? 'text-contrast' : 'text-secondary line-through'">
              {{ nameOf(item) }}
            </span>
            <span class="block break-all text-sm text-secondary">
              {{ item.projectId ? formatSize(item.sizeBytes) : t('content.manual') }}
            </span>
          </span>
          <Button
            v-if="updates[item.fileName]"
            :disabled="locked"
            @click="update(item)"
          >
            <DownloadIcon aria-hidden="true" /> {{ t('content.updateTo', { version: updates[item.fileName] ?? '' }) }}
          </Button>
          <button
            type="button"
            class="icon-button disabled:opacity-50"
            :disabled="locked"
            :aria-label="`${t('content.remove')}: ${item.title ?? item.fileName}`"
            :title="t('content.remove')"
            @click="remove(item)"
          >
            <TrashIcon class="size-icon-sm" aria-hidden="true" />
          </button>
        </li>
      </ul>
    </template>

    <ContentBrowser
      v-else-if="section === 'browse' && record"
      kind="mod"
      :server-id="serverId"
      :server-kind="record.kind"
      :game-version="record.version"
      :installed="installedProjects"
      :working="working"
      :locked="locked"
      :locked-text="state?.running ? t('content.stopFirst') : undefined"
      @choose="installProject"
    />

    <!-- Modpack -->
    <div v-else>
      <p class="m-0 mb-4 text-secondary">
        {{ t('content.modpackText', { kind: record?.kind ?? '', version: record?.version ?? '' }) }}
      </p>
      <ModpackBrowser
        :server-id="serverId"
        :server-kind="record?.kind"
        :game-version="record?.version"
        :locked-text="state?.running ? t('content.stopFirst') : undefined"
        :action-label="t('content.install')"
        :disabled="locked"
        @picked="importModpack"
      />
    </div>
  </template>
</template>
