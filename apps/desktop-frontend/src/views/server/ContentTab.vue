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
import type { ContentVersion, InstalledModView, ProjectSummary, SoulshaleDownloadKind, SoulshalePlugin, UpdateReport } from '../../api';
import ContentBrowser from '../../components/ContentBrowser.vue';
import ModpackBrowser from '../../components/ModpackBrowser.vue';
import Notice from '../../components/Notice.vue';
import ProjectIcon from '../../components/ProjectIcon.vue';
import SoulshaleBrowser from '../../components/SoulshaleBrowser.vue';
import StopFirst from '../../components/StopFirst.vue';
import Toggle from '../../components/Toggle.vue';
import TabBar from '../../components/TabBar.vue';
import { confirm } from '../../composables/feedback';
import { forgetPack } from '../../composables/modpacks';
import { installModpack, refreshStates, run, useServer } from '../../composables/servers';
import { isHorizon, isSoulshale, usesPlugins } from '../../composables/serverTabs';
import { projectIcons } from '../../composables/projectIcons';
import { runTask, useProgress } from '../../composables/tasks';
import { formatSize, t, tBackend, tn } from '../../i18n';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

const props = defineProps<{ serverId: number }>();
const { record, state } = useServer(() => props.serverId);

type Section = 'installed' | 'soulshale' | 'browse' | 'modpack';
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

/** Fogat has nothing to look for: Horizon's mods are only its own. */
const horizon = computed(() => isHorizon(record.value?.kind));
const vanilla = computed(() => record.value?.kind === 'Vanilla' || horizon.value);
const soulshale = computed(() => isSoulshale(record.value?.kind));
const plugins = computed(() => usesPlugins(record.value?.kind ?? ''));
const locked = computed(
  () => Boolean(state.value?.running || state.value?.busy) || working.value !== null,
);
const sections = computed(() => [
  { value: 'installed' as Section, label: t('content.installed'), count: installed.value.length, icon: CheckCircleIcon },
  ...(soulshale.value
    ? [
        { value: 'soulshale' as Section, label: t('content.soulshalePlugins'), icon: PackageClosedIcon },
        { value: 'browse' as Section, label: t('content.javaPlugins'), icon: SearchIcon },
      ]
    : [{ value: 'browse' as Section, label: t('content.browse'), icon: SearchIcon }]),
  ...(plugins.value || soulshale.value
    ? []
    : [{ value: 'modpack' as Section, label: t('content.modpack'), icon: PackageClosedIcon }]),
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
  if (soulshale.value) {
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

// Updates: checked by opening the server, unless it cannot be done
const cancelling = ref(false);
const { step } = useProgress(() => props.serverId);
const updating = computed(() => Boolean(state.value?.checking));
/** They stop the server by themselves, so it may be on. */
const updateLocked = computed(() => Boolean(state.value?.busy) || working.value !== null);

async function updateChecked(key: string, items: InstalledModView[], shown: { title: string; icon?: string | null }) {
  const names = items.map((item) => item.fileName);
  if (!names.length || !(await accepted(names.map(typeOf)))) return;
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
  await change(item.fileName, () => run(() => api.setModEnabled(props.serverId, item.fileName, enabled)));
}

async function turnOnPlugins() {
  if (!(await accepted([], t('content.turnOn')))) return;
  await change('plugins', () => run(() => api.turnOnSoulshalePlugins(props.serverId)));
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
    installed.value.filter((item) => !item.projectId && (!soulshale.value || typeOf(item.fileName) === 'java'))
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
  const title = t(soulshale.value ? 'content.addPlugin' : 'content.addFile');
  const extensions = soulshale.value ? Object.keys(TYPES) : ['jar'];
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
  <div v-if="vanilla" class="max-w-xl">
    <h2 class="panel-title">{{ t(horizon ? 'content.horizonTitle' : 'content.vanillaTitle') }}</h2>
    <p class="m-0 mt-1 leading-relaxed text-secondary">{{ t(horizon ? 'content.horizonText' : 'content.vanillaText') }}</p>
  </div>

  <template v-else>
    <StopFirst v-if="state?.running && !updating" :server-id="serverId" :text="t('content.stopFirst')" class="mb-5" />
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
    <TabBar v-model="section" :tabs="sections" :label="t(soulshale ? 'tabs.plugins' : 'content.label')" class="mb-4 self-start" />

    <!-- Installed -->
    <template v-if="section === 'installed'">
      <p v-if="loading" class="text-secondary">{{ t('common.loading') }}</p>
      <div v-else-if="!installed.length" class="panel">
        <h2 class="panel-title">{{ t('content.emptyTitle') }}</h2>
        <p class="m-0 mt-1 text-secondary">{{ t(soulshale ? 'content.emptyTextSoulshale' : 'content.emptyText') }}</p>
        <Button type="colored" class="mt-4" @click="section = soulshale ? 'soulshale' : 'browse'">
          <SearchIcon aria-hidden="true" /> {{ t('content.browse') }}
        </Button>
        <Button class="ms-2 mt-4" :disabled="locked" @click="addFiles">
          <PlusIcon aria-hidden="true" /> {{ t(soulshale ? 'content.addPlugin' : 'content.addFile') }}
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
        <Button v-if="unknown" :loading="working === 'identify'" :disabled="locked" :title="t('content.identifyHint')" @click="identify">
          <SparklesIcon aria-hidden="true" /> {{ t('content.identify') }}
        </Button>
        <Button :loading="working === 'add'" :disabled="locked" @click="addFiles">
          <PlusIcon aria-hidden="true" /> {{ t(soulshale ? 'content.addPlugin' : 'content.addFile') }}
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
            <span class="break-all text-sm text-secondary" :class="soulshale ? '' : 'block'">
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
      <p v-if="soulshale && hasWasm" class="m-0 mt-2 text-sm text-secondary">{{ t('content.wasmHint') }}</p>
    </template>

    <SoulshaleBrowser
      v-else-if="section === 'soulshale'"
      :installed="installedProjects"
      :working="working"
      :locked="locked"
      @install="installListed"
    />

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
