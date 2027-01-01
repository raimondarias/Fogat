<script setup lang="ts">
import { CheckIcon, FolderOpenIcon, SearchIcon, TrashIcon, UploadIcon, WorldIcon } from '@orbiont/assets';
import { open } from '@tauri-apps/plugin-dialog';
import { computed, onMounted, ref, watch } from 'vue';

import * as api from '../../api';
import type { ContentVersion, ProjectSummary, WorldInfo } from '../../api';
import ContentBrowser from '../../components/ContentBrowser.vue';
import TabBar from '../../components/TabBar.vue';
import { confirm } from '../../composables/feedback';
import { needsRestart } from '../../composables/restart';
import { refreshStates, run, useServer } from '../../composables/servers';
import { isBedrock } from '../../composables/serverTabs';
import { runTask } from '../../composables/tasks';
import { isFar } from '../../farCalls';
import { formatDate, formatSize, t } from '../../i18n';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

const props = defineProps<{ serverId: number }>();
const { record, state } = useServer(() => props.serverId);

const bedrock = computed(() => isBedrock(record.value?.kind));

/** The files to add are in this PC: another device cannot take them. */
const far = computed(() => isFar(props.serverId));

type Section = 'worlds' | 'browse';
const section = ref<Section>('worlds');
const worlds = ref<WorldInfo[]>([]);
const loading = ref(true);
const working = ref<string | null>(null);
const locked = computed(
  () => Boolean(state.value?.busy) || working.value !== null,
);
const sections = computed(() => [
  { value: 'worlds' as Section, label: t('worlds.worlds'), count: worlds.value.length, icon: WorldIcon },
  ...(far.value ? [] : [{ value: 'browse' as Section, label: t('worlds.browseMaps'), icon: SearchIcon }]),
]);

async function load() {
  await run(async () => {
    worlds.value = await api.listWorlds(props.serverId);
  });
  loading.value = false;
}
// The server creates its world on its first start.
watch(() => state.value?.running, load);
onMounted(load);

async function change(
  key: string,
  shown: { title: string; icon?: string | null; done: string },
  restarts: boolean,
  action: () => Promise<unknown>,
) {
  working.value = key;
  const done = await runTask({ ...shown, serverId: props.serverId, done: () => shown.done }, action);
  if (done && restarts) needsRestart(props.serverId);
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
const askUse = (name: string) =>
  confirm({
    title: t('worlds.installTitle', { name }),
    text: t('worlds.installText'),
    option: t('worlds.installUse'),
    optionOn: true,
    confirmLabel: t('content.install'),
  });
async function addWorld(directory: boolean) {
  const path = await open({
    directory,
    multiple: false,
    title: t('worlds.pick'),
    ...(directory ? {} : { filters: [worldFile.value] }),
  });
  if (typeof path !== 'string') return;
  const name = path.split(/[\\/]/).pop() ?? path;
  const { confirmed, option } = await askUse(name);
  if (!confirmed) return;
  await change('add', { title: name, done: t('worlds.installed') }, option, () =>
    api.installWorld(props.serverId, path, option),
  );
}

const activate = (item: WorldInfo) =>
  change(item.name, { title: item.name, done: t('worlds.activated', { name: item.name }) }, true, () =>
    api.activateWorld(props.serverId, item.name),
  );

async function removeWorld(item: WorldInfo) {
  const { confirmed } = await confirm({
    title: t('worlds.deleteTitle', { name: item.name }),
    text: [
      item.active ? t('worlds.deleteActive') : t('worlds.deleteText'),
      item.active && state.value?.running ? t('running.restarts') : '',
    ].filter(Boolean).join(' '),
    confirmLabel: t('worlds.delete'),
    danger: true,
  });
  if (confirmed) {
    await change(item.name, { title: item.name, done: t('worlds.deleted', { name: item.name }) }, false, () =>
      api.deleteWorld(props.serverId, item.name),
    );
  }
}

/** Some maps for Bedrock have packs inside, or only packs. */
async function installMap(project: ProjectSummary, version: ContentVersion) {
  const { confirmed, option } = await askUse(project.title);
  if (!confirmed) return;
  await change(
    project.projectId,
    { title: project.title, icon: project.iconUrl, done: t('content.installedOk', { name: project.title }) },
    option,
    () => api.installFromCurseforge(props.serverId, 'world', project, version.id, option),
  );
}
</script>

<template>
  <TabBar v-model="section" :tabs="sections" :label="t('tabs.worlds')" class="mb-4 self-start" />

  <p v-if="loading" class="m-0 text-secondary">{{ t('common.loading') }}</p>

  <template v-else-if="section === 'worlds'">
    <div class="flex flex-wrap items-center gap-2">
      <p v-if="!far" class="m-0 min-w-64 flex-1 leading-relaxed text-secondary">{{ t('worlds.text') }}</p>
      <Button v-if="!far" type="colored" :loading="working === 'add'" :disabled="locked" @click="addWorld(false)">
        <UploadIcon aria-hidden="true" /> {{ t(bedrock ? 'worlds.fromMcworld' : 'worlds.fromZip') }}
      </Button>
      <Button v-if="!far" :disabled="locked" @click="addWorld(true)">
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
        <Button
          icon-only
          :disabled="locked"
          :aria-label="`${t('worlds.delete')}: ${item.name}`"
          :title="t('worlds.delete')"
          @click="removeWorld(item)"
        >
          <TrashIcon class="size-icon-sm" aria-hidden="true" />
        </Button>
      </li>
    </ul>
  </template>

  <ContentBrowser
    v-else-if="record"
    kind="world"
    :server-id="serverId"
    :server-kind="record.kind"
    :working="working"
    :locked="locked"
    :search-label="t('worlds.searchMaps')"
    @choose="installMap"
  />
</template>
