<script setup lang="ts">
import { CheckCircleIcon, PlusIcon, SearchIcon, TrashIcon } from '@orbiont/assets';
import { open } from '@tauri-apps/plugin-dialog';
import { computed, onMounted, ref, watch } from 'vue';

import * as api from '../../api';
import type { ContentVersion, DatapackView, ProjectSummary } from '../../api';
import ContentBrowser from '../../components/ContentBrowser.vue';
import ProjectIcon from '../../components/ProjectIcon.vue';
import Select from '../../components/Select.vue';
import TabBar from '../../components/TabBar.vue';
import { confirm } from '../../composables/feedback';
import { projectIcons } from '../../composables/projectIcons';
import { runChangeTask } from '../../composables/restart';
import { refreshStates, run, useServer } from '../../composables/servers';
import { isFar } from '../../farCalls';
import { formatSize, t, tn } from '../../i18n';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

const props = defineProps<{ serverId: number }>();
const { record, state } = useServer(() => props.serverId);

type Section = 'installed' | 'browse';
const section = ref<Section>('installed');
const datapacks = ref<DatapackView[]>([]);
const icons = projectIcons(() => datapacks.value.map((pack) => pack.projectId));
const worlds = ref<string[]>([]);
/** World whose datapacks are shown. */
const world = ref('');
const loading = ref(true);
const working = ref<string | null>(null);
const locked = computed(() => Boolean(state.value?.busy) || working.value !== null);
const sections = computed(() => [
  { value: 'installed' as Section, label: t('content.installed'), count: datapacks.value.length, icon: CheckCircleIcon },
  { value: 'browse' as Section, label: t('content.browse'), icon: SearchIcon },
]);
// Before its first start the server has a name for its world, but no world.
const worldOptions = computed(() =>
  [...new Set([...worlds.value, world.value])].filter(Boolean).map((name) => ({ value: name, label: name })),
);

async function loadDatapacks() {
  if (!world.value) return;
  await run(async () => {
    datapacks.value = await api.listDatapacks(props.serverId, world.value);
  });
}
async function load() {
  await run(async () => {
    const found = await api.listWorlds(props.serverId);
    worlds.value = found.map((item) => item.name);
    if (!worlds.value.includes(world.value)) {
      const active = found.find((item) => item.active)?.name;
      // Its settings may not be for whoever is looking.
      const named = async () => (await api.getProperties(props.serverId).catch((error) => (isFar(props.serverId) ? {} : Promise.reject(error)) as Record<string, string>))['level-name'];
      world.value = active ?? ((await named()) || 'world');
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
  await runChangeTask({ ...shown, serverId: props.serverId, done: () => shown.done }, action);
  working.value = null;
  void refreshStates();
  await load();
}

const nameOf = (pack: DatapackView) => pack.title ?? pack.fileName.replace(/\.zip$/i, '');
const iconOf = (pack: DatapackView) => icons.value[pack.projectId ?? ''] ?? null;
const installedIds = computed(() => datapacks.value.flatMap((pack) => pack.projectId ?? []));

const installPack = (project: ProjectSummary, version: ContentVersion) =>
  change(
    project.projectId,
    { title: project.title, icon: project.iconUrl, done: t('content.installedOk', { name: project.title }) },
    () => api.installDatapack(props.serverId, world.value, version.id, project.projectId),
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
  <div class="mb-4 flex flex-wrap items-center gap-x-4 gap-y-3">
    <TabBar v-model="section" :tabs="sections" :label="t('tabs.datapacks')" />
    <label v-if="worldOptions.length > 1" class="flex items-center gap-2 text-secondary">
      {{ t('worlds.world') }}
      <Select v-model="world" class="w-48" :options="worldOptions" :aria-label="t('worlds.world')" />
    </label>
  </div>

  <p v-if="loading" class="m-0 text-secondary">{{ t('common.loading') }}</p>

  <template v-else-if="section === 'installed'">
    <div class="flex flex-wrap items-center gap-2">
      <p class="m-0 min-w-64 flex-1 leading-relaxed text-secondary">{{ t('worlds.packsText') }}</p>
      <Button type="colored" @click="section = 'browse'">
        <SearchIcon aria-hidden="true" /> {{ t('content.browse') }}
      </Button>
      <Button v-if="!isFar(serverId)" :loading="working === 'pack'" :disabled="locked" @click="addPacks">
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
        <Button
          icon-only
          :disabled="locked"
          :aria-label="`${t('content.remove')}: ${nameOf(pack)}`"
          :title="t('content.remove')"
          @click="removePack(pack)"
        >
          <TrashIcon class="size-icon-sm" aria-hidden="true" />
        </Button>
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
    :search-label="t('worlds.searchPacks')"
    @choose="installPack"
  />
</template>
