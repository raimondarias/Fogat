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
import { useRoute } from 'vue-router';

import * as api from '../../api';
import type { ContentVersion, InstalledModView, ListedPlugin, ProjectSummary, SoulshaleDownloadKind, SoulshalePlugin, UpdateReport } from '../../api';
import ContentBrowser from '../../components/ContentBrowser.vue';
import ModpackBrowser from '../../components/ModpackBrowser.vue';
import Notice from '../../components/Notice.vue';
import PluginBrowser from '../../components/PluginBrowser.vue';
import ProjectIcon from '../../components/ProjectIcon.vue';
import SoulshaleBrowser from '../../components/SoulshaleBrowser.vue';
import Toggle from '../../components/Toggle.vue';
import TabBar from '../../components/TabBar.vue';
import { confirm } from '../../composables/feedback';
import { forgetPack } from '../../composables/modpacks';
import { needsRestart, runChange, runChangeTask } from '../../composables/restart';
import { installModpack, refreshStates, run, useServer } from '../../composables/servers';
import { isSoulshale, jarsOf, ownPlugins } from '../../composables/serverTabs';
import { projectIcons } from '../../composables/projectIcons';
import { useProgress } from '../../composables/tasks';
import { isFar } from '../../farCalls';
import { formatSize, t, tBackend, tn } from '../../i18n';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

const props = defineProps<{ serverId: number }>();
const { record, state } = useServer(() => props.serverId);

type Section = 'installed' | 'listed' | 'soulshale' | 'plugin' | 'mod' | 'modpack';
const section = ref<Section>('installed');
const route = useRoute();
// Comes from the notice of a modpack that was downloaded.
watch(
  () => route.query.section,
  (wanted) => {
    if (wanted === 'modpack') section.value = 'modpack';
  },
  { immediate: true },
);
const installed = ref<InstalledModView[]>([]);
const icons = projectIcons(() => installed.value.map((item) => item.projectId));
const updates = ref<Record<string, string>>({});
const loading = ref(true);
/** Project or file being worked on; only one change at a time. */
const working = ref<string | null>(null);

const soulshale = computed(() => isSoulshale(record.value?.kind));
/** How the plugins of Altay and Endstone end; none for the rest. */
const endings = computed(() => ownPlugins(record.value?.kind));
const listed = computed(() => endings.value.length > 0);
/** Another device gets by itself what is in Modrinth, and nothing else. */
const far = computed(() => isFar(props.serverId));
/** What this server loads; an Arclight, both. */
const jars = computed(() => jarsOf(record.value?.kind, record.value?.variant));
const both = computed(() => jars.value.length > 1);
const locked = computed(
  () => Boolean(state.value?.busy) || working.value !== null,
);
const sections = computed(() => [
  { value: 'installed' as Section, label: t('content.installed'), count: installed.value.length, icon: CheckCircleIcon },
  ...(soulshale.value && !far.value ? [{ value: 'soulshale' as Section, label: t('content.soulshalePlugins'), icon: PackageClosedIcon }] : []),
  ...(listed.value ? [{ value: 'listed' as Section, label: t('content.browse'), icon: SearchIcon }] : []),
  ...jars.value.map((kind) => ({
    value: kind as Section,
    label: t(soulshale.value ? 'content.javaPlugins' : !both.value ? 'content.browse' : kind === 'mod' ? 'content.browseMods' : 'content.browsePlugins'),
    icon: SearchIcon,
  })),
  ...(jars.value.includes('mod') && !both.value && !far.value
    ? [{ value: 'modpack' as Section, label: t('content.modpack'), icon: PackageClosedIcon }]
    : []),
]);
const installedProjects = computed(() => installed.value.flatMap((item) => item.projectId ?? []));

/** Types of Soulshale plugins, by the end of the file name. */
type PluginType = 'native' | 'wasm' | 'java';
const TYPES: Record<string, PluginType> = { soul: 'native', wasm: 'wasm', jar: 'java' };
const TYPE_LABELS = { native: 'content.typeNative', wasm: 'content.typeWasm', java: 'content.typeJava' } as const;
function typeOf(fileName: string): PluginType | null {
  const extension = fileName.replace(/\.disabled$/i, '').split('.').pop() ?? '';
  return TYPES[extension.toLowerCase()] ?? null;
}
/** Whether a Soulshale server loads its plugins. */
const pluginsOn = ref(true);
const enabledTypes = computed(
  () => new Set(installed.value.filter((item) => item.enabled).flatMap((item) => typeOf(item.fileName) ?? [])),
);
const hasWasm = computed(() => installed.value.some((item) => typeOf(item.fileName) === 'wasm'));

/** Warns before plugins that are not isolated start to load. */
async function accepted(adding: (PluginType | null)[], confirmLabel = t('content.install')) {
  if (!soulshale.value) return true;
  // While they are off, the installed ones start to load too.
  const starting = new Set(
    pluginsOn.value
      ? adding.filter((type) => type && !enabledTypes.value.has(type))
      : [...adding, ...enabledTypes.value],
  );
  const warnings = [
    { type: 'native', title: 'content.nativeTitle', text: 'content.nativeText' },
    { type: 'java', title: 'content.javaTitle', text: 'content.javaText' },
  ] as const;
  for (const { type, title, text } of warnings) {
    if (!starting.has(type)) continue;
    const { confirmed } = await confirm({ title: t(title), text: t(text), confirmLabel, danger: true });
    if (!confirmed) return false;
  }
  return true;
}

async function loadInstalled() {
  await run(async () => {
    installed.value = await api.listInstalledMods(props.serverId);
  });
  if (soulshale.value && !far.value) {
    await run(async () => {
      pluginsOn.value = await api.soulshalePluginsOn(props.serverId);
    });
  }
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
) => change(key, () => runChangeTask({ serverId: props.serverId, ...shown }, action));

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

// Updates: checked by opening the server, unless it cannot be done
const cancelling = ref(false);
const { step } = useProgress(() => props.serverId);
const updating = computed(() => Boolean(state.value?.checking));
/** They stop the server by themselves, so it may be on. */
const updateLocked = computed(() => Boolean(state.value?.busy) || working.value !== null);

async function updateChecked(key: string, items: InstalledModView[], shown: { title: string; icon?: string | null }) {
  const names = items.map((item) => item.fileName);
  if (!names.length || !(await accepted(names.map(typeOf)))) return;
  // The check looks for the faults of Java servers.
  if (far.value || listed.value) {
    let count = 0;
    await task(key, { ...shown, done: () => tn('content.updatedAll', count) }, async () => (count = await api.updateAllMods(props.serverId, names)));
    return;
  }
  const { confirmed, option } = await confirm({
    title: tn('content.checkTitle', names.length),
    text: [t('content.checkText'), state.value?.running ? t('content.checkRunning') : ''].filter(Boolean).join(' '),
    option: t('content.checkBackup'),
    confirmLabel: t('content.checkUpdate'),
  });
  if (!confirmed) return;
  cancelling.value = false;
  let report: UpdateReport | null = null;
  setTimeout(refreshStates, 500);
  await task(
    key,
    {
      ...shown,
      done: () => {
        if (!report || report.brokenBefore || report.cannotCheck) return t('content.uncheckedTitle');
        if (report.held.length || report.unsure.length) return t('content.heldTitle');
        return report.updated.length ? tn('content.checkedAll', report.updated.length) : t('content.checkedNone');
      },
    },
    async () => (report = await api.updateChecked(props.serverId, names, option)),
  );
  if (report) await explain(report, names, key, shown);
}

async function explain(report: UpdateReport, names: string[], key: string, shown: { title: string; icon?: string | null }) {
  undone.value = { held: report.held, unsure: report.unsure };
  if (!report.brokenBefore && !report.cannotCheck) return;
  const { confirmed } = await confirm({
    title: t('content.uncheckedTitle'),
    text: report.cannotCheck
      ? t('content.cannotCheck', { reason: tBackend(report.cannotCheck) })
      : t('content.brokenBefore'),
    confirmLabel: t('content.uncheckedUpdate'),
  });
  if (!confirmed) return;
  let count = 0;
  await task(
    key,
    { ...shown, done: () => tn('content.updatedAll', count) },
    async () => (count = await api.updateAllMods(props.serverId, names)),
  );
}

/** What the last update took back, until the next one. */
const undone = ref<{ held: string[]; unsure: string[] }>({ held: [], unsure: [] });

async function cancelCheck() {
  cancelling.value = true;
  await run(() => api.cancelUpdate(props.serverId));
}

const update = (item: InstalledModView) =>
  updateChecked(item.fileName, [item], { title: nameOf(item), icon: iconOf(item) });

async function setEnabled(item: InstalledModView, enabled: boolean) {
  if (enabled && !(await accepted([typeOf(item.fileName)], t('content.turnOn')))) return;
  await change(item.fileName, () => runChange(props.serverId, () => api.setModEnabled(props.serverId, item.fileName, enabled)));
}

async function turnOnPlugins() {
  if (!(await accepted([], t('content.turnOn')))) return;
  await change('plugins', () => runChange(props.serverId, () => api.turnOnSoulshalePlugins(props.serverId)));
}

async function installListed(listed: SoulshalePlugin, kind: SoulshaleDownloadKind) {
  if (!(await accepted([kind]))) return;
  await task(
    listed.projectId,
    {
      title: listed.title,
      icon: listed.iconUrl,
      done: () => t('content.installedOk', { name: listed.title }),
    },
    () => api.installMod(props.serverId, listed.projectId, kind),
  );
}

async function installPlugin(plugin: ListedPlugin) {
  await task(
    plugin.projectId,
    { title: plugin.title, icon: plugin.iconUrl, done: () => t('content.installedOk', { name: plugin.title }) },
    () => api.installMod(props.serverId, plugin.projectId, null),
  );
}

async function installProject(project: ProjectSummary, version: ContentVersion) {
  // Modrinth only has Java plugins for Soulshale.
  if (!(await accepted(['java']))) return;
  await task(
    project.projectId,
    {
      title: project.title,
      icon: project.iconUrl,
      done: () => t('content.installedOk', { name: project.title }),
    },
    () => api.installMod(props.serverId, project.projectId, version.id),
  );
}

async function importModpack(path: string, _info: api.PackInfo, downloadId?: number) {
  // The installation screen covers this page until it ends.
  if (await installModpack(props.serverId, path)) {
    needsRestart(props.serverId);
    section.value = 'installed';
    if (downloadId) forgetPack(downloadId);
  }
  await loadInstalled();
}

// Installed: everything at once
const updatable = computed(() => installed.value.filter((item) => updates.value[item.fileName]));
// Only Java ones can be looked up on Modrinth for Soulshale.
const unknown = computed(
  () =>
    listed.value ? 0 : installed.value.filter((item) => !item.projectId && (!soulshale.value || typeOf(item.fileName) === 'java'))
      .length,
);
const filter = ref('');
const shown = computed(() => {
  const text = filter.value.trim().toLowerCase();
  return installed.value.filter((item) =>
    `${item.title ?? ''} ${item.fileName}`.toLowerCase().includes(text),
  );
});

const updateAll = () =>
  updateChecked('all', updatable.value, { title: t('content.updateAll', { count: updatable.value.length }) });

async function addFiles() {
  const title = t(soulshale.value || listed.value ? 'content.addPlugin' : 'content.addFile');
  const extensions = soulshale.value ? Object.keys(TYPES) : listed.value ? endings.value : ['jar'];
  const picked = await open({
    multiple: true,
    title,
    filters: [{ name: extensions.map((one) => `.${one}`).join(' '), extensions }],
  });
  const paths = typeof picked === 'string' ? [picked] : (picked ?? []);
  if (!paths.length) return;
  if (!(await accepted(paths.map(typeOf)))) return;
  await task(
    'add',
    { title, done: () => tn('content.added', paths.length) },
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
  <Notice v-if="soulshale && !loading && !pluginsOn && enabledTypes.size" kind="warning" class="mb-5">
    <strong class="text-contrast">{{ t('content.pluginsOffTitle') }}</strong>
    <p class="m-0">{{ t('content.pluginsOffText') }}</p>
    <template #actions>
      <Button :loading="working === 'plugins'" :disabled="locked" @click="turnOnPlugins">
        {{ t('content.turnOnPlugins') }}
      </Button>
    </template>
  </Notice>
  <Notice v-if="updating" class="mb-5">
    <strong class="text-contrast">{{ t('content.checking') }}</strong>
    <p class="m-0" aria-live="polite">{{ step }}</p>
    <template #actions>
      <Button :disabled="cancelling" @click="cancelCheck">
        {{ t(cancelling ? 'content.checkCancelling' : 'content.checkCancel') }}
      </Button>
    </template>
  </Notice>
  <Notice v-else-if="undone.held.length || undone.unsure.length" kind="warning" class="mb-5">
    <strong class="text-contrast">{{ t('content.heldTitle') }}</strong>
    <p v-if="undone.held.length" class="m-0">{{ t('content.held', { names: undone.held.join(', ') }) }}</p>
    <p v-if="undone.unsure.length" class="m-0">{{ t('content.unsure', { names: undone.unsure.join(', ') }) }}</p>
  </Notice>
  <TabBar v-model="section" :tabs="sections" :label="t(both ? 'content.label' : jars[0] === 'mod' ? 'tabs.mods' : 'tabs.plugins')" class="mb-4 self-start" />

  <!-- Installed -->
  <template v-if="section === 'installed'">
    <p v-if="loading" class="text-secondary">{{ t('common.loading') }}</p>
    <div v-else-if="!installed.length" class="panel">
      <h2 class="panel-title">{{ t('content.emptyTitle') }}</h2>
      <p class="m-0 mt-1 text-secondary">{{ t(soulshale || listed ? 'content.emptyTextSoulshale' : 'content.emptyText') }}</p>
      <Button type="colored" class="mt-4" @click="section = soulshale && !far ? 'soulshale' : listed ? 'listed' : (jars[0] ?? 'installed')">
        <SearchIcon aria-hidden="true" /> {{ t('content.browse') }}
      </Button>
      <Button v-if="!far" class="ms-2 mt-4" :disabled="locked" @click="addFiles">
        <PlusIcon aria-hidden="true" /> {{ t(soulshale || listed ? 'content.addPlugin' : 'content.addFile') }}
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
      <Button v-if="updatable.length" type="colored" :loading="working === 'all'" :disabled="updateLocked" @click="updateAll">
        <RefreshCwIcon aria-hidden="true" /> {{ t('content.updateAll', { count: updatable.length }) }}
      </Button>
      <Button v-if="unknown && !far" :loading="working === 'identify'" :disabled="locked" :title="t('content.identifyHint')" @click="identify">
        <SparklesIcon aria-hidden="true" /> {{ t('content.identify') }}
      </Button>
      <Button v-if="!far" :loading="working === 'add'" :disabled="locked" @click="addFiles">
        <PlusIcon aria-hidden="true" /> {{ t(soulshale || listed ? 'content.addPlugin' : 'content.addFile') }}
      </Button>
    </div>
    <p v-if="installed.length && !shown.length" class="text-secondary">{{ t('content.noResults') }}</p>
    <ul v-if="shown.length" class="panel m-0 mt-3 list-none !py-2">
      <li v-for="item in shown" :key="item.fileName" class="row">
        <Toggle
          :model-value="item.enabled"
          :label="t('content.enable', { name: item.title ?? item.fileName })"
          :disabled="locked"
          @update:model-value="setEnabled(item, $event)"
        />
        <ProjectIcon :url="iconOf(item)" class="size-11" :class="item.enabled ? '' : 'opacity-50'" />
        <span class="min-w-48 flex-1">
          <span class="block break-words font-semibold" :class="item.enabled ? 'text-contrast' : 'text-secondary line-through'">
            {{ nameOf(item) }}
          </span>
          <span
            v-if="soulshale && typeOf(item.fileName)"
            class="me-2 inline-block rounded-md bg-surface-4 px-1.5 py-0.5 text-xs font-semibold text-secondary"
          >
            {{ t(TYPE_LABELS[typeOf(item.fileName)!]) }}
          </span>
          <span v-else-if="both" class="me-2 inline-block rounded-md bg-surface-4 px-1.5 py-0.5 text-xs font-semibold text-secondary">
            {{ t(item.isMod ? 'content.isMod' : 'content.isPlugin') }}
          </span>
          <span class="break-all text-sm text-secondary" :class="soulshale || both ? '' : 'block'">
            {{ item.projectId ? formatSize(item.sizeBytes) : t('content.manual') }}
          </span>
        </span>
        <Button
          v-if="updates[item.fileName]"
          :disabled="updateLocked"
          @click="update(item)"
        >
          <DownloadIcon aria-hidden="true" /> {{ t('content.updateTo', { version: updates[item.fileName] ?? '' }) }}
        </Button>
        <Button
          icon-only
          :disabled="locked"
          :aria-label="`${t('content.remove')}: ${item.title ?? item.fileName}`"
          :title="t('content.remove')"
          @click="remove(item)"
        >
          <TrashIcon class="size-icon-sm" aria-hidden="true" />
        </Button>
      </li>
    </ul>
    <p v-if="soulshale && hasWasm" class="m-0 mt-2 text-sm text-secondary">{{ t('content.wasmHint') }}</p>
  </template>

  <PluginBrowser
    v-else-if="section === 'listed' && record"
    :server-id="serverId"
    :kind="record.kind"
    :installed="installedProjects"
    :working="working"
    :locked="locked"
    @install="installPlugin"
  />

  <SoulshaleBrowser
    v-else-if="section === 'soulshale'"
    :installed="installedProjects"
    :working="working"
    :locked="locked"
    @install="installListed"
  />

  <ContentBrowser
    v-else-if="(section === 'plugin' || section === 'mod') && record"
    :key="section"
    :kind="section"
    :server-id="serverId"
    :server-kind="record.kind"
    :game-version="record.version"
    :installed="installedProjects"
    :working="working"
    :locked="locked"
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
      :action-label="t('content.install')"
      :disabled="locked"
      @picked="importModpack"
    />
  </div>
</template>
