<script setup lang="ts">
import { CheckCircleIcon, ImageIcon, PlusIcon, SearchIcon, TrashIcon } from '@orbiont/assets';
import { open } from '@tauri-apps/plugin-dialog';
import { computed, onMounted, ref, watch } from 'vue';

import * as api from '../../api';
import type { Addon, ContentVersion, ProjectSummary } from '../../api';
import ContentBrowser from '../../components/ContentBrowser.vue';
import ProjectIcon from '../../components/ProjectIcon.vue';
import TabBar from '../../components/TabBar.vue';
import Toggle from '../../components/Toggle.vue';
import { confirm } from '../../composables/feedback';
import { projectIcons } from '../../composables/projectIcons';
import { runChange, runChangeTask } from '../../composables/restart';
import { refreshStates, run, useServer } from '../../composables/servers';
import { t, tn } from '../../i18n';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

/** Add-ons of Mojang's Bedrock server, for the world in use. */
const props = defineProps<{ serverId: number }>();
const { state } = useServer(() => props.serverId);

const addons = ref<Addon[]>([]);
const loading = ref(true);
/** What is being worked on; only one change at a time. */
const working = ref<string | null>(null);
const locked = computed(() => Boolean(state.value?.busy) || working.value !== null);
type Section = 'installed' | 'addon' | 'texture';
const section = ref<Section>('installed');
const sections = computed(() => [
  { value: 'installed' as Section, label: t('content.installed'), count: addons.value.length, icon: CheckCircleIcon },
  { value: 'addon' as Section, label: t('addons.browse'), icon: SearchIcon },
  { value: 'texture' as Section, label: t('addons.browseTextures'), icon: ImageIcon },
]);
const icons = projectIcons(() => addons.value.map((addon) => addon.projectId));
const installedIds = computed(() => addons.value.flatMap((addon) => addon.projectId ?? []));

async function load() {
  await run(async () => (addons.value = await api.listAddons(props.serverId)));
  loading.value = false;
}
watch(() => props.serverId, load);
onMounted(load);

async function change(
  key: string,
  shown: { title: string; icon?: string | null; done: () => string },
  action: () => Promise<unknown>,
) {
  working.value = key;
  await runChangeTask({ serverId: props.serverId, ...shown }, action);
  working.value = null;
  void refreshStates();
  await load();
}

async function add() {
  const picked = await open({
    multiple: true,
    title: t('addons.add'),
    filters: [{ name: '.mcaddon, .mcpack', extensions: ['mcaddon', 'mcpack', 'zip'] }],
  });
  const paths = typeof picked === 'string' ? [picked] : (picked ?? []);
  if (!paths.length) return;
  let count = 0;
  await change(
    'add',
    { title: t('addons.add'), done: () => tn('addons.added', count) },
    async () => (count = await api.addAddons(props.serverId, paths)),
  );
}

async function toggle(addon: Addon, on: boolean) {
  working.value = addon.id;
  await runChange(props.serverId, () => api.setAddonActive(props.serverId, addon.id, on));
  working.value = null;
  await load();
}

async function remove(addon: Addon) {
  const { confirmed } = await confirm({
    title: t('content.removeTitle', { name: addon.name }),
    text: t('addons.removeText'),
    confirmLabel: t('content.remove'),
    danger: true,
  });
  if (!confirmed) return;
  await change(addon.id, { title: addon.name, done: () => t('content.removed', { name: addon.name }) }, () =>
    api.removeAddon(props.serverId, addon.id),
  );
}

const install = (project: ProjectSummary, version: ContentVersion) =>
  change(
    project.projectId,
    {
      title: project.title,
      icon: project.iconUrl,
      done: () => t('content.installedOk', { name: project.title }),
    },
    () => api.installFromCurseforge(props.serverId, section.value === 'texture' ? 'texture' : 'addon', project, version.id, false),
  );
</script>

<template>
  <TabBar v-model="section" :tabs="sections" :label="t('tabs.addons')" class="mb-4 self-start" />

  <ContentBrowser
    v-if="section !== 'installed'"
    :key="section"
    :kind="section"
    :server-id="serverId"
    server-kind="Bedrock"
    :installed="installedIds"
    :working="working"
    :locked="locked"
    :search-label="t(section === 'texture' ? 'addons.searchTextures' : 'addons.searchAddons')"
    @choose="install"
  />
  <template v-else>
  <div class="flex flex-wrap items-center gap-2">
    <p class="m-0 min-w-64 flex-1 leading-relaxed text-secondary">{{ t('addons.text') }}</p>
    <Button type="colored" :loading="working === 'add'" :disabled="locked" @click="add">
      <PlusIcon aria-hidden="true" /> {{ t('addons.add') }}
    </Button>
  </div>
  <p v-if="loading" class="text-secondary">{{ t('common.loading') }}</p>
  <div v-else-if="!addons.length" class="panel mt-4">
    <h3 class="panel-title">{{ t('addons.emptyTitle') }}</h3>
    <p class="m-0 mt-1 text-secondary">{{ t('addons.emptyText') }}</p>
  </div>
  <ul v-else class="panel m-0 mt-4 list-none !py-2">
    <li v-for="addon in addons" :key="addon.id" class="row">
      <Toggle
        :model-value="addon.active"
        :label="t('content.enable', { name: addon.name })"
        :disabled="locked"
        @update:model-value="toggle(addon, $event)"
      />
      <ProjectIcon :url="icons[addon.projectId ?? ''] ?? null" class="size-11" :class="addon.active ? '' : 'opacity-50'" />
      <span class="min-w-48 flex-1">
        <span class="block break-words font-semibold" :class="addon.active ? 'text-contrast' : 'text-secondary'" dir="auto">
          {{ addon.name }}
        </span>
        <span class="block text-sm text-secondary">
          {{ t(addon.kind === 'behavior' ? 'addons.behavior' : 'addons.resource') }} · {{ addon.version }}
          <template v-if="addon.project && addon.project !== addon.name"> · {{ addon.project }}</template>
        </span>
      </span>
      <Button
        icon-only
        :disabled="locked"
        :aria-label="`${t('content.remove')}: ${addon.name}`"
        :title="t('content.remove')"
        @click="remove(addon)"
      >
        <TrashIcon class="size-icon-sm" aria-hidden="true" />
      </Button>
    </li>
  </ul>
  </template>
</template>
