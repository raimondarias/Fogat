<script setup lang="ts">
import {
  CheckIcon,
  FolderOpenIcon,
  PackageClosedIcon,
  PlusIcon,
  SearchIcon,
  TrashIcon,
  UploadIcon,
  WorldIcon,
} from '@orbiont/assets';
import { open } from '@tauri-apps/plugin-dialog';
import { computed, onMounted, ref, watch } from 'vue';

import * as api from '../../api';
import type { ContentVersion, DatapackView, ProjectSummary, WorldInfo } from '../../api';
import ContentBrowser from '../../components/ContentBrowser.vue';
import ProjectIcon from '../../components/ProjectIcon.vue';
import Select from '../../components/Select.vue';
import StopFirst from '../../components/StopFirst.vue';
import TabBar from '../../components/TabBar.vue';
import { confirm } from '../../composables/feedback';
import { refreshStates, run, useServer } from '../../composables/servers';
import { isBedrock } from '../../composables/serverTabs';
import { projectIcons } from '../../composables/projectIcons';
import { runTask } from '../../composables/tasks';
import { formatDate, formatSize, t, tn } from '../../i18n';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

const props = defineProps<{ serverId: number }>();
const { record, state } = useServer(() => props.serverId);

const bedrock = computed(() => isBedrock(record.value?.kind));

type Section = 'worlds' | 'datapacks' | 'browse';
const section = ref<Section>('worlds');
const worlds = ref<WorldInfo[]>([]);
const datapacks = ref<DatapackView[]>([]);
const icons = projectIcons(() => datapacks.value.map((pack) => pack.projectId));
/** World whose datapacks are shown. */
const world = ref('');
const loading = ref(true);
const working = ref<string | null>(null);
const locked = computed(
  () => Boolean(state.value?.running || state.value?.busy) || working.value !== null,
);
const sections = computed(() => [
  { value: 'worlds' as Section, label: t('worlds.worlds'), count: worlds.value.length, icon: WorldIcon },
  { value: 'datapacks' as Section, label: t('worlds.datapacks'), count: datapacks.value.length, icon: PackageClosedIcon },
  { value: 'browse' as Section, label: t('worlds.browse'), icon: SearchIcon },
]);
const worldOptions = computed(() => {
  // Before its first start the server has a name for its world, but no world.
  const names = worlds.value.map((item) => item.name);
  return [...new Set([...names, world.value])].filter(Boolean).map((name) => ({ value: name, label: name }));
});

async function loadDatapacks() {
  if (!world.value || bedrock.value) return;
  await run(async () => {
    datapacks.value = await api.listDatapacks(props.serverId, world.value);
  });
}
async function load() {
  await run(async () => {
    worlds.value = await api.listWorlds(props.serverId);
    if (!worlds.value.some((item) => item.name === world.value)) {
      const active = worlds.value.find((item) => item.active)?.name;
      world.value = active ?? ((await api.getProperties(props.serverId))['level-name'] || 'world');
    }
  });
  await loadDatapacks();
  loading.value = false;
}
watch(world, loadDatapacks);
// The server creates its world on its first start.
watch(() => state.value?.running, load);
onMounted(load);

async function change(
  key: string,
  shown: { title: string; icon?: string | null; done: string },
  action: () => Promise<unknown>,
) {
  working.value = key;
  await runTask({ ...shown, serverId: props.serverId, done: () => shown.done }, action);
  working.value = null;
  void refreshStates();
  await load();
}

// Worlds
const worldFile = computed(() =>
  bedrock.value
    ? { name: '.mcworld, .zip', extensions: ['mcworld', 'zip'] }
    : { name: '.zip', extensions: ['zip'] },
);
async function addWorld(directory: boolean) {
  const path = await open({
    directory,
    multiple: false,
    title: t('worlds.pick'),
    ...(directory ? {} : { filters: [worldFile.value] }),
  });
  if (typeof path !== 'string') return;
  const name = path.split(/[\\/]/).pop() ?? path;
  const { confirmed, option } = await confirm({
    title: t('worlds.installTitle', { name }),
    text: t('worlds.installText'),
    option: t('worlds.installUse'),
    optionOn: true,
    confirmLabel: t('content.install'),
  });
  if (!confirmed) return;
  await change('add', { title: name, done: t('worlds.installed') }, () =>
    api.installWorld(props.serverId, path, option),
  );
}

const activate = (item: WorldInfo) =>
  change(item.name, { title: item.name, done: t('worlds.activated', { name: item.name }) }, () =>
    api.activateWorld(props.serverId, item.name),
  );

async function removeWorld(item: WorldInfo) {
  const { confirmed } = await confirm({
    title: t('worlds.deleteTitle', { name: item.name }),
    text: item.active ? t('worlds.deleteActive') : t('worlds.deleteText'),
    confirmLabel: t('worlds.delete'),
    danger: true,
  });
  if (confirmed) {
    await change(item.name, { title: item.name, done: t('worlds.deleted', { name: item.name }) }, () =>
      api.deleteWorld(props.serverId, item.name),
    );
  }
}

// Datapacks
const nameOf = (pack: DatapackView) => pack.title ?? pack.fileName.replace(/\.zip$/i, '');
const iconOf = (pack: DatapackView) => icons.value[pack.projectId ?? ''] ?? null;
const installedIds = computed(() => datapacks.value.flatMap((pack) => pack.projectId ?? []));

const installPack = (project: ProjectSummary, version: ContentVersion) =>
  change(
    project.projectId,
    { title: project.title, icon: project.iconUrl, done: t('content.installedOk', { name: project.title }) },
    () => api.installDatapack(props.serverId, world.value, version.id),
  );

async function addPacks() {
  const picked = await open({
    multiple: true,
    title: t('worlds.addPack'),
    filters: [{ name: '.zip', extensions: ['zip'] }],
  });
  const paths = typeof picked === 'string' ? [picked] : (picked ?? []);
  if (!paths.length) return;
  await change('pack', { title: t('worlds.addPack'), done: tn('content.added', paths.length) }, () =>
    api.addDatapacks(props.serverId, world.value, paths),
  );
}

async function removePack(pack: DatapackView) {
  const { confirmed } = await confirm({
    title: t('content.removeTitle', { name: nameOf(pack) }),
    text: t('worlds.removePackText'),
    confirmLabel: t('content.remove'),
    danger: true,
  });
  if (confirmed) {
    await change(
      pack.fileName,
      { title: nameOf(pack), icon: iconOf(pack), done: t('content.removed', { name: nameOf(pack) }) },
      () => api.removeDatapack(props.serverId, world.value, pack.fileName),
    );
  }
}
</script>

<template>
  <StopFirst v-if="state?.running" :server-id="serverId" :text="t(bedrock ? 'worlds.stopBedrock' : 'worlds.stopFirst')" class="mb-5" />
  <div v-if="!bedrock" class="mb-4 flex flex-wrap items-center gap-x-4 gap-y-3">
    <TabBar v-model="section" :tabs="sections" :label="t('tabs.worlds')" />
    <label v-if="section !== 'worlds' && worldOptions.length > 1" class="flex items-center gap-2 text-secondary">
      {{ t('worlds.world') }}
      <Select v-model="world" class="w-48" :options="worldOptions" :aria-label="t('worlds.world')" />
    </label>
  </div>

  <p v-if="loading" class="m-0 text-secondary">{{ t('common.loading') }}</p>

  <template v-else-if="section === 'worlds'">
    <div class="flex flex-wrap items-center gap-2">
      <p class="m-0 min-w-64 flex-1 leading-relaxed text-secondary">{{ t('worlds.text') }}</p>
      <Button type="colored" :loading="working === 'add'" :disabled="locked" @click="addWorld(false)">
        <UploadIcon aria-hidden="true" /> {{ t(bedrock ? 'worlds.fromMcworld' : 'worlds.fromZip') }}
      </Button>
      <Button :disabled="locked" @click="addWorld(true)">
        <FolderOpenIcon aria-hidden="true" /> {{ t('worlds.fromFolder') }}
      </Button>
    </div>
    <div v-if="!worlds.length" class="panel mt-4">
      <h3 class="panel-title">{{ t('worlds.emptyTitle') }}</h3>
      <p class="m-0 mt-1 text-secondary">{{ t('worlds.emptyText') }}</p>
    </div>
    <ul v-else class="panel m-0 mt-4 list-none !py-2">
      <li v-for="item in worlds" :key="item.name" class="row">
        <div class="min-w-48 flex-1">
          <p class="m-0 flex flex-wrap items-center gap-2 break-all font-semibold text-contrast">
            <bdi>{{ item.name }}</bdi>
            <span v-if="item.active" class="rounded-md bg-brand-highlight px-1.5 text-xs font-bold leading-5 text-contrast">
              {{ t('worlds.inUse') }}
            </span>
          </p>
          <p class="m-0 text-sm text-secondary">
            {{ formatSize(item.sizeBytes) }}
            <template v-if="item.version"> · Minecraft {{ item.version }}</template>
            <template v-if="item.modified"> · {{ formatDate(new Date(item.modified).toISOString(), true) }}</template>
          </p>
        </div>
        <Button v-if="!item.active" :disabled="locked" :aria-label="`${t('worlds.use')}: ${item.name}`" @click="activate(item)">
          <CheckIcon aria-hidden="true" /> {{ t('worlds.use') }}
        </Button>
        <button
          type="button"
          class="icon-button"
          :disabled="locked"
          :aria-label="`${t('worlds.delete')}: ${item.name}`"
          :title="t('worlds.delete')"
          @click="removeWorld(item)"
        >
          <TrashIcon class="size-icon-sm" aria-hidden="true" />
        </button>
      </li>
    </ul>
  </template>

  <template v-else-if="section === 'datapacks'">
    <div class="flex flex-wrap items-center gap-2">
      <p class="m-0 min-w-64 flex-1 leading-relaxed text-secondary">{{ t('worlds.packsText') }}</p>
      <Button type="colored" @click="section = 'browse'">
        <SearchIcon aria-hidden="true" /> {{ t('content.browse') }}
      </Button>
      <Button :loading="working === 'pack'" :disabled="locked" @click="addPacks">
        <PlusIcon aria-hidden="true" /> {{ t('worlds.addPack') }}
      </Button>
    </div>
    <div v-if="!datapacks.length" class="panel mt-4">
      <h3 class="panel-title">{{ t('worlds.noPacksTitle') }}</h3>
      <p class="m-0 mt-1 text-secondary">{{ t('worlds.noPacksText') }}</p>
    </div>
    <ul v-else class="panel m-0 mt-4 list-none !py-2">
      <li v-for="pack in datapacks" :key="pack.fileName" class="row">
        <ProjectIcon :url="iconOf(pack)" class="size-11" />
        <div class="min-w-48 flex-1">
          <p class="m-0 break-all font-semibold text-contrast">{{ nameOf(pack) }}</p>
          <p class="m-0 text-sm" :class="pack.valid ? 'text-secondary' : 'text-orange'">
            {{ pack.valid ? formatSize(pack.sizeBytes) : t('worlds.badPack') }}
          </p>
        </div>
        <button
          type="button"
          class="icon-button"
          :disabled="locked"
          :aria-label="`${t('content.remove')}: ${nameOf(pack)}`"
          :title="t('content.remove')"
          @click="removePack(pack)"
        >
          <TrashIcon class="size-icon-sm" aria-hidden="true" />
        </button>
      </li>
    </ul>
  </template>

  <ContentBrowser
    v-else-if="record"
    kind="datapack"
    :server-id="serverId"
    :server-kind="record.kind"
    :game-version="record.version"
    :installed="installedIds"
    :working="working"
    :locked="locked"
    :locked-text="state?.running ? t('worlds.stopFirst') : undefined"
    :search-label="t('worlds.searchPacks')"
    @choose="installPack"
  />
</template>
