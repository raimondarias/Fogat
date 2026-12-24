<script setup lang="ts">
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import {
  ArchiveIcon,
  CheckIcon,
  DownloadIcon,
  FolderOpenIcon,
  HistoryIcon,
  PlayIcon,
  PlusIcon,
  RefreshCwIcon,
  SaveIcon,
  SearchIcon,
  StopCircleIcon,
  TrashIcon,
} from '@orbiont/assets';
import { nextTick, onMounted, onUnmounted, ref, watch } from 'vue';
import { RouterLink, useRoute } from 'vue-router';

import {
  acceptEula,
  addPlayer,
  createBackup,
  deleteBackup,
  getProperties,
  getServerState,
  importMrpack,
  installMod,
  installServer,
  listBackups,
  listInstalledMods,
  listModVersions,
  listPlayers,
  listServers,
  errorMessage,
  openServerFolder,
  removeMod,
  removePlayer,
  restartServer,
  restoreBackup,
  saveProperties,
  searchMods,
  sendConsoleCommand,
  startServer,
  stopServer,
  updateMod,
  updateServerRam,
  type BackupInfo,
  type InstalledModView,
  type ModVersionSummary,
  type PlayerEntry,
  type PlayerList,
  type ProjectSummary,
  type ServerRecord,
  type ServerState,
} from '../api';
import RamSelect from '../components/RamSelect.vue';
import Select from '../components/Select.vue';
import { locale, t } from '../i18n';
import { softwareIcon } from '../softwareIcons';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

const route = useRoute();
const serverId = Number(route.params.id);

const record = ref<ServerRecord | null>(null);
const state = ref<ServerState | null>(null);
const loading = ref(true);
const loadError = ref('');
const actionError = ref('');
const busyWith = ref<string | null>(null);
const forceArmed = ref(false);

const consoleLines = ref<string[]>([]);
const installLines = ref<string[]>([]);
const consoleCommand = ref('');
const consoleBox = ref<HTMLElement | null>(null);
const autoScroll = ref(true);
const ramDraft = ref<number | undefined>(undefined);
const ramSaved = ref(false);
const tab = ref<'properties' | 'players' | 'backups' | 'browse'>('properties');

// Properties
const fullMap = ref<Record<string, string>>({});
const propertiesError = ref('');
const loadPropertiesError = ref('');
const propertiesSaved = ref(false);
const fields = ref<Record<string, string>>({});
const TEXT_FIELDS = [
  'server-port',
  'motd',
  'max-players',
  'spawn-protection',
  'view-distance',
  'simulation-distance',
  'level-name',
];
const SELECT_FIELDS = ['gamemode', 'difficulty', 'online-mode', 'pvp', 'enable-whitelist'];
const selectOptions: Record<string, string[]> = {
  gamemode: ['survival', 'creative', 'adventure', 'spectator'],
  difficulty: ['peaceful', 'easy', 'normal', 'hard'],
  'online-mode': ['true', 'false'],
  pvp: ['true', 'false'],
  'enable-whitelist': ['true', 'false'],
};

function propertyOptions(key: string) {
  return [
    { value: '', label: '—' },
    ...(selectOptions[key] ?? []).map((v) => ({ value: v, label: v })),
  ];
}

// Players
const lists = ref<Record<PlayerList, PlayerEntry[]>>({
  whitelist: [],
  ops: [],
  bannedPlayers: [],
  bannedIps: [],
});
const playersError = ref('');
const newNames = ref<Record<PlayerList, string>>({
  whitelist: '',
  ops: '',
  bannedPlayers: '',
  bannedIps: '',
});
const reasons = ref<Record<string, string>>({});
const SECTIONS: { list: PlayerList; title: string }[] = [
  { list: 'whitelist', title: 'detail.playersWhitelist' },
  { list: 'ops', title: 'detail.playersOps' },
  { list: 'bannedPlayers', title: 'detail.playersBanned' },
  { list: 'bannedIps', title: 'detail.playersBannedIps' },
];

let unlistenConsole: UnlistenFn | undefined;
let unlistenInstall: UnlistenFn | undefined;
let stateTimer: ReturnType<typeof setInterval> | undefined;
let forceTimer: ReturnType<typeof setTimeout> | undefined;

function stateText(): string {
  if (!state.value) return '';
  if (state.value.running) return t('detail.stateRunning');
  if (!state.value.installed) return t('detail.stateNotInstalled');
  return record.value?.installed ? t('detail.stateReady') : t('detail.stateStopped');
}

async function refreshState() {
  try {
    state.value = await getServerState(serverId);
  } catch {
    // Polling must not break the screen; the visible error is on initial load.
  }
}

async function loadAll() {
  loading.value = true;
  loadError.value = '';
  try {
    const all = await listServers();
    record.value = all.find((s) => s.id === serverId) ?? null;
    if (!record.value) throw new Error('not-found');
    ramDraft.value = record.value.ramMb;
    state.value = await getServerState(serverId);
    await loadProperties();
    await loadPlayers();
    await loadBackups();
  } catch (e) {
    loadError.value =
      errorMessage(e) === 'not-found'
        ? t('detail.loadError', { error: 'server not found' })
        : t('detail.loadError', { error: errorMessage(e) });
  } finally {
    loading.value = false;
  }
}

async function loadProperties() {
  try {
    fullMap.value = await getProperties(serverId);
    for (const key of [...TEXT_FIELDS, ...SELECT_FIELDS]) {
      fields.value[key] = fullMap.value[key] ?? '';
    }
  } catch (e) {
    loadPropertiesError.value = t('detail.propsLoadError', { error: errorMessage(e) });
  }
}

async function loadPlayers() {
  try {
    for (const section of SECTIONS) {
      lists.value[section.list] = await listPlayers(serverId, section.list);
    }
  } catch (e) {
    playersError.value = t('detail.playersLoadError', { error: errorMessage(e) });
  }
}

async function savePropertiesLocal() {
  propertiesError.value = '';
  propertiesSaved.value = false;
  const updated: Record<string, string> = { ...fullMap.value };
  for (const key of [...TEXT_FIELDS, ...SELECT_FIELDS]) {
    const valor = (fields.value[key] ?? '').trim();
    if (valor === '') delete updated[key];
    else updated[key] = valor;
  }
  try {
    await saveProperties(serverId, updated);
    fullMap.value = updated;
    propertiesSaved.value = true;
  } catch (e) {
    propertiesError.value = t('detail.propsError', { error: errorMessage(e) });
  }
}

async function withBusy(name: string, accion: () => Promise<void>) {
  busyWith.value = name;
  actionError.value = '';
  try {
    await accion();
  } catch (e) {
    actionError.value = t('detail.actionError', { error: errorMessage(e) });
  } finally {
    busyWith.value = null;
    await refreshState();
  }
}

async function installNow() {
  await withBusy('install', async () => {
    record.value = await installServer(serverId);
  });
}

async function startNow() {
  await withBusy('start', async () => {
    await startServer(serverId);
  });
}

async function stopNow(forzar: boolean) {
  if (forzar) {
    if (!forceArmed.value) {
      forceArmed.value = true;
      clearTimeout(forceTimer);
      forceTimer = setTimeout(() => (forceArmed.value = false), 4000);
      return;
    }
    forceArmed.value = false;
    clearTimeout(forceTimer);
  }
  await withBusy(forzar ? 'kill' : 'stop', async () => {
    await stopServer(serverId, forzar);
  });
}

async function restartNow() {
  await withBusy('restart', async () => {
    await restartServer(serverId);
  });
}

const acceptsEula = ref(false);
async function saveEulaAcceptance() {
  await withBusy('eula', async () => {
    await acceptEula(serverId);
    acceptsEula.value = false;
  });
}

async function sendCommand() {
  const comando = consoleCommand.value.trim();
  if (!comando) return;
  try {
    await sendConsoleCommand(serverId, comando);
    consoleCommand.value = '';
  } catch (e) {
    actionError.value = t('detail.actionError', { error: errorMessage(e) });
  }
}

async function addPlayerEntry(list: PlayerList) {
  const name = newNames.value[list].trim();
  if (!name) return;
  playersError.value = '';
  try {
    lists.value[list] = await addPlayer(serverId, list, name, reasons.value[list]);
    newNames.value[list] = '';
    reasons.value[list] = '';
  } catch (e) {
    playersError.value = t('detail.playersError', { error: errorMessage(e) });
  }
}

async function removePlayerEntry(list: PlayerList, name: string) {
  playersError.value = '';
  try {
    lists.value[list] = await removePlayer(serverId, list, name);
  } catch (e) {
    playersError.value = t('detail.playersError', { error: errorMessage(e) });
  }
}

function lineClass(line: string): string {
  if (line.includes('ERROR')) return 'text-red';
  if (line.includes('WARN')) return 'text-orange';
  return '';
}

function clearConsole() {
  consoleLines.value = [];
}

async function openFolder() {
  actionError.value = '';
  try {
    await openServerFolder(serverId);
  } catch (e) {
    actionError.value = t('detail.actionError', { error: errorMessage(e) });
  }
}

async function saveRam() {
  ramSaved.value = false;
  actionError.value = '';
  if (!ramDraft.value || !Number.isInteger(ramDraft.value) || ramDraft.value <= 0) {
    actionError.value = t('detail.ramError', { error: t('create.errorRam') });
    return;
  }
  await withBusy('ram', async () => {
    record.value = await updateServerRam(serverId, ramDraft.value as number);
    ramSaved.value = true;
  });
}

// Backups tab
const backups = ref<BackupInfo[]>([]);
const backupsError = ref('');
const creatingBackup = ref(false);
const backupCreated = ref(false);
const armedRestore = ref<string | null>(null);
const busyBackup = ref<string | null>(null);

function readableDate(iso: string): string {
  if (!iso) return '';
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return iso;
  return new Intl.DateTimeFormat(locale.value === 'en' ? 'en-US' : 'es-ES', {
    dateStyle: 'medium',
    timeStyle: 'short',
  }).format(date);
}

function fmtMb(bytes: number): string {
  return `${(bytes / 1048576).toFixed(1)} MB`;
}

function backupKindLabel(kind: string): string {
  if (kind === 'auto') return t('detail.backupKindAuto');
  if (kind === 'scheduled') return t('detail.backupKindScheduled');
  return t('detail.backupKindManual');
}

async function loadBackups() {
  try {
    backups.value = await listBackups(serverId);
  } catch (e) {
    backupsError.value = t('detail.backupsLoadError', { error: errorMessage(e) });
  }
}

async function createBackupNow() {
  creatingBackup.value = true;
  backupCreated.value = false;
  backupsError.value = '';
  try {
    await createBackup(serverId);
    backupCreated.value = true;
    await loadBackups();
  } catch (e) {
    backupsError.value = t('detail.actionError', { error: errorMessage(e) });
  } finally {
    creatingBackup.value = false;
  }
}

async function restoreBackupNow(fileName: string) {
  if (armedRestore.value !== fileName) {
    armedRestore.value = fileName;
    return;
  }
  armedRestore.value = null;
  busyBackup.value = fileName;
  backupsError.value = '';
  try {
    await restoreBackup(serverId, fileName);
    await loadBackups();
    await loadAll();
  } catch (e) {
    backupsError.value = t('detail.actionError', { error: errorMessage(e) });
  } finally {
    busyBackup.value = null;
  }
}

async function deleteBackupNow(fileName: string) {
  busyBackup.value = fileName;
  backupsError.value = '';
  try {
    await deleteBackup(serverId, fileName);
    await loadBackups();
  } catch (e) {
    backupsError.value = t('detail.actionError', { error: errorMessage(e) });
  } finally {
    busyBackup.value = null;
  }
}

// Browse tab (Modrinth)
const searchQuery = ref('');
const searching = ref(false);
const searchError = ref('');
const results = ref<ProjectSummary[]>([]);
const versionsByProject = ref<Record<string, ModVersionSummary[]>>({});
const loadingVersionsFor = ref<string | null>(null);
const versionsErrorByProject = ref<Record<string, string>>({});
const installingVersionId = ref<string | null>(null);
const installed = ref<InstalledModView[]>([]);
const installedLoaded = ref(false);
const contentError = ref('');
const busyContent = ref<string | null>(null);
const mrpackPath = ref('');
const importingMrpack = ref(false);
const mrpackDone = ref('');

async function loadInstalled() {
  contentError.value = '';
  try {
    installed.value = await listInstalledMods(serverId);
    installedLoaded.value = true;
  } catch (e) {
    contentError.value = t('detail.browseLoadError', { error: errorMessage(e) });
  }
}

async function doSearch() {
  const query = searchQuery.value.trim();
  if (!query) return;
  searching.value = true;
  searchError.value = '';
  try {
    results.value = await searchMods(query);
  } catch (e) {
    searchError.value = t('detail.browseLoadError', { error: errorMessage(e) });
  } finally {
    searching.value = false;
  }
}

async function toggleVersions(projectId: string) {
  if (versionsByProject.value[projectId]) {
    delete versionsByProject.value[projectId];
    return;
  }
  loadingVersionsFor.value = projectId;
  delete versionsErrorByProject.value[projectId];
  try {
    versionsByProject.value[projectId] = await listModVersions(serverId, projectId);
  } catch (e) {
    versionsErrorByProject.value[projectId] = t('detail.browseLoadError', {
      error: errorMessage(e),
    });
  } finally {
    loadingVersionsFor.value = null;
  }
}

async function installFromModrinth(projectId: string, versionId: string) {
  installingVersionId.value = versionId;
  contentError.value = '';
  try {
    await installMod(serverId, projectId, versionId);
    await loadInstalled();
    await loadBackups();
    delete versionsByProject.value[projectId];
  } catch (e) {
    contentError.value = t('detail.actionError', { error: errorMessage(e) });
  } finally {
    installingVersionId.value = null;
  }
}

async function updateInstalled(fileName: string) {
  busyContent.value = fileName;
  contentError.value = '';
  try {
    await updateMod(serverId, fileName);
    await loadInstalled();
    await loadBackups();
  } catch (e) {
    contentError.value = t('detail.actionError', { error: errorMessage(e) });
  } finally {
    busyContent.value = null;
  }
}

async function removeInstalled(fileName: string) {
  busyContent.value = fileName;
  contentError.value = '';
  try {
    await removeMod(serverId, fileName);
    await loadInstalled();
    await loadBackups();
  } catch (e) {
    contentError.value = t('detail.actionError', { error: errorMessage(e) });
  } finally {
    busyContent.value = null;
  }
}

async function doImportMrpack() {
  const path = mrpackPath.value.trim();
  if (!path) return;
  importingMrpack.value = true;
  mrpackDone.value = '';
  contentError.value = '';
  try {
    const outcome = await importMrpack(serverId, path);
    mrpackDone.value = t('detail.mrpackDone', {
      downloaded: outcome.downloaded,
      skipped: outcome.skipped,
    });
    mrpackPath.value = '';
    await loadInstalled();
    await loadBackups();
  } catch (e) {
    contentError.value = t('detail.actionError', { error: errorMessage(e) });
  } finally {
    importingMrpack.value = false;
  }
}

watch(tab, (value) => {
  if (value === 'browse' && !installedLoaded.value) void loadInstalled();
});

watch(consoleLines, async () => {
  if (!autoScroll.value) return;
  await nextTick();
  if (consoleBox.value) consoleBox.value.scrollTop = consoleBox.value.scrollHeight;
});

onMounted(async () => {
  await loadAll();
  unlistenConsole = await listen<{ serverId: number; line: string }>(
    'server-console',
    (event) => {
      if (event.payload.serverId !== serverId) return;
      consoleLines.value.push(event.payload.line);
      if (consoleLines.value.length > 1000) consoleLines.value.shift();
    },
  );
  unlistenInstall = await listen<{ serverId: number; message: string }>(
    'server-install-progress',
    (event) => {
      if (event.payload.serverId !== serverId) return;
      installLines.value.push(event.payload.message);
      if (installLines.value.length > 100) installLines.value.shift();
    },
  );
  stateTimer = setInterval(refreshState, 2000);
});

onUnmounted(() => {
  unlistenConsole?.();
  unlistenInstall?.();
  if (stateTimer) clearInterval(stateTimer);
  if (forceTimer) clearTimeout(forceTimer);
});
</script>

<template>
  <section>
    <RouterLink to="/" class="text-secondary underline">{{ t('detail.back') }}</RouterLink>

    <p v-if="loading" class="text-secondary" aria-live="polite">{{ t('common.loading') }}</p>
    <p
      v-else-if="loadError"
      role="alert"
      class="mt-4 rounded-xl border border-red bg-highlight-red px-4 py-3"
    >
      {{ loadError }}
    </p>

    <template v-else-if="record && state">
      <div class="mt-4 flex flex-wrap items-start gap-4">
        <h1 class="m-0 min-w-0 flex-1 text-2xl font-bold text-contrast">{{ record.name }}</h1>
        <span
          class="rounded-lg px-3 py-1.5 text-sm font-semibold"
          :class="state.running ? 'bg-green text-surface-1' : 'bg-surface-4 text-primary'"
          aria-live="polite"
        >
          {{ stateText() }}
        </span>
      </div>
      <p class="mt-2 flex flex-wrap items-center gap-x-4 gap-y-1 text-sm text-secondary">
        <span class="inline-flex items-center gap-1.5">
          <img
            v-if="softwareIcon(record.kind)"
            :src="softwareIcon(record.kind)"
            alt=""
            class="size-4 rounded-[3px] object-contain"
            aria-hidden="true"
          />
          {{ record.kind }}
        </span>
        <span>{{ t('servers.version', { value: record.version }) }}</span>
        <span>{{ t('servers.ram', { value: record.ramMb }) }}</span>
        <span v-if="record.javaMajor">{{ t('detail.javaLabel', { value: record.javaMajor }) }}</span>
        <span class="break-all">{{ state.dirPath }}</span>
        <Button size="sm" @click="openFolder">
          <FolderOpenIcon aria-hidden="true" />
          {{ t('detail.openFolder') }}
        </Button>
      </p>

      <form class="mt-4 flex flex-wrap items-end gap-3" novalidate @submit.prevent="saveRam">
        <div>
          <label for="field-ram-server" class="mb-2 block font-semibold text-contrast">
            {{ t('create.ram') }}
          </label>
          <div class="w-52">
            <RamSelect
              id="field-ram-server"
              v-model="ramDraft"
              :disabled="state.running"
            />
          </div>
        </div>
        <Button
          type="submit"
          native-type="submit"
          size="sm"
          :loading="busyWith === 'ram'"
          :disabled="state.running || busyWith !== null"
        >
          <SaveIcon aria-hidden="true" /> {{ t('detail.ramSave') }}
        </Button>
        <p v-if="ramSaved" aria-live="polite" class="m-0 pb-2 text-sm text-green">
          {{ t('detail.ramSaved') }}
        </p>
      </form>

      <p
        v-if="actionError"
        role="alert"
        class="mt-4 rounded-xl border border-red bg-highlight-red px-4 py-3"
      >
        {{ actionError }}
      </p>

      <!-- EULA: only with explicit acceptance on this screen -->
      <div
        v-if="state.installed && state.eula !== true"
        class="mt-6 rounded-2xl border border-surface-5 bg-surface-3 p-5"
      >
        <h2 class="m-0 text-lg font-bold text-contrast">{{ t('detail.eulaTitle') }}</h2>
        <p class="text-secondary">{{ t('detail.eulaText') }}</p>
        <label class="flex items-center gap-2 font-medium">
          <input v-model="acceptsEula" type="checkbox" class="size-4" />
          <span>{{ t('detail.eulaAccept') }}</span>
        </label>
        <div class="mt-4">
          <Button
            type="colored"
            color="brand"
            :disabled="!acceptsEula || busyWith !== null"
            :loading="busyWith === 'eula'"
            @click="saveEulaAcceptance"
          >
            <CheckIcon aria-hidden="true" /> {{ t('detail.eulaButton') }}
          </Button>
        </div>
        <p class="m-0 mt-3 text-sm text-secondary">{{ t('detail.eulaNotAccepted') }}</p>
      </div>
      <p v-else-if="state.eula === true" class="mt-4 text-green">{{ t('detail.eulaAccepted') }}</p>

      <!-- Acciones del server -->
      <div class="mt-6 flex flex-wrap gap-3">
        <Button
          v-if="!state.installed"
          type="colored"
          color="brand"
          :loading="busyWith === 'install'"
          :disabled="busyWith !== null"
          @click="installNow"
        >
          {{ busyWith === 'install' ? t('detail.installing') : t('detail.install') }}
        </Button>
        <template v-else-if="!state.running">
          <Button
            type="colored"
            color="brand"
            :loading="busyWith === 'start'"
            :disabled="busyWith !== null"
            @click="startNow"
          >
            <PlayIcon aria-hidden="true" /> {{ t('detail.start') }}
          </Button>
        </template>
        <template v-else>
          <Button :loading="busyWith === 'stop'" :disabled="busyWith !== null" @click="stopNow(false)">
            <StopCircleIcon aria-hidden="true" /> {{ t('detail.stop') }}
          </Button>
          <Button :loading="busyWith === 'restart'" :disabled="busyWith !== null" @click="restartNow">
            <RefreshCwIcon aria-hidden="true" /> {{ t('detail.restart') }}
          </Button>
          <Button
            type="outlined"
            color="red"
            :loading="busyWith === 'kill'"
            :disabled="busyWith !== null"
            @click="stopNow(true)"
          >
            {{ forceArmed ? t('detail.forceConfirm') : t('detail.forceStop') }}
          </Button>
        </template>
      </div>

      <div
        v-if="installLines.length > 0"
        class="mt-5 rounded-2xl border border-surface-5 bg-surface-2 p-4"
        :aria-label="t('detail.installProgress')"
      >
        <h2 class="m-0 mb-2 text-sm font-bold text-contrast">{{ t('detail.installProgress') }}</h2>
        <ul class="thin-scroll m-0 max-h-32 list-none overflow-y-auto p-0 text-sm text-secondary">
          <li v-for="(line, i) in installLines" :key="i">{{ line }}</li>
        </ul>
      </div>

      <!-- Live console -->
      <div class="mt-8 flex flex-wrap items-center gap-3">
        <h2 class="m-0 text-lg font-bold text-contrast">{{ t('detail.console') }}</h2>
        <label class="flex items-center gap-2 text-sm text-secondary">
          <input v-model="autoScroll" type="checkbox" class="size-4" />
          <span>{{ t('detail.autoScroll') }}</span>
        </label>
        <Button size="sm" :disabled="consoleLines.length === 0" @click="clearConsole">
          {{ t('detail.clearConsole') }}
        </Button>
      </div>
      <div
        ref="consoleBox"
        class="thin-scroll mt-3 h-80 overflow-y-auto rounded-2xl border border-surface-5 bg-surface-2 p-4 font-mono text-sm leading-relaxed"
        aria-live="polite"
      >
        <p
          v-for="(line, i) in consoleLines"
          :key="i"
          class="m-0 whitespace-pre-wrap break-words"
          :class="lineClass(line)"
        >
          {{ line }}
        </p>
      </div>
      <form class="mt-3 flex gap-3" @submit.prevent="sendCommand">
        <div class="min-w-0 flex-1">
          <Input
            id="field-console"
            v-model="consoleCommand"
            wrapper-class="w-full"
            :placeholder="t('detail.consolePlaceholder')"
            :disabled="!state.running"
          />
        </div>
        <Button type="submit" native-type="submit" :disabled="!state.running || !consoleCommand.trim()">
          {{ t('detail.send') }}
        </Button>
      </form>

      <!-- Tabs -->
      <div class="mt-8 flex gap-2" role="group" :aria-label="record.name">
        <Button
          :type="tab === 'properties' ? 'colored' : 'base'"
          :color="tab === 'properties' ? 'brand' : undefined"
          :aria-pressed="tab === 'properties'"
          @click="tab = 'properties'"
        >
          {{ t('detail.tabProperties') }}
        </Button>
        <Button
          :type="tab === 'players' ? 'colored' : 'base'"
          :color="tab === 'players' ? 'brand' : undefined"
          :aria-pressed="tab === 'players'"
          @click="tab = 'players'"
        >
          {{ t('detail.tabPlayers') }}
        </Button>
        <Button
          :type="tab === 'backups' ? 'colored' : 'base'"
          :color="tab === 'backups' ? 'brand' : undefined"
          :aria-pressed="tab === 'backups'"
          @click="tab = 'backups'"
        >
          {{ t('detail.tabBackups') }}
        </Button>
        <Button
          :type="tab === 'browse' ? 'colored' : 'base'"
          :color="tab === 'browse' ? 'brand' : undefined"
          :aria-pressed="tab === 'browse'"
          @click="tab = 'browse'"
        >
          {{ t('detail.tabBrowse') }}
        </Button>
      </div>

      <!-- Properties -->
      <form
        v-if="tab === 'properties'"
        class="mt-5 grid max-w-xl grid-cols-2 gap-5"
        novalidate
        @submit.prevent="savePropertiesLocal"
      >
        <p
          v-if="loadPropertiesError"
          role="alert"
          class="col-span-2 m-0 rounded-xl border border-red bg-highlight-red px-4 py-3"
        >
          {{ loadPropertiesError }}
        </p>
        <div v-for="key in TEXT_FIELDS" :key="key" class="min-w-0">
          <label :for="`prop-${key}`" class="mb-2 block font-semibold text-contrast">{{ key }}</label>
          <Input :id="`prop-${key}`" v-model="fields[key]" wrapper-class="w-full" />
        </div>
        <div v-for="key in SELECT_FIELDS" :key="key" class="min-w-0">
          <label :for="`prop-${key}`" class="mb-2 block font-semibold text-contrast">{{ key }}</label>
          <Select :id="`prop-${key}`" v-model="fields[key]" :options="propertyOptions(key)" />
        </div>
        <p
          v-if="propertiesError"
          role="alert"
          class="col-span-2 m-0 rounded-xl border border-red bg-highlight-red px-4 py-3"
        >
          {{ propertiesError }}
        </p>
        <p v-else-if="propertiesSaved" aria-live="polite" class="col-span-2 m-0 text-green">
          {{ t('detail.propsSaved') }}
        </p>
        <div class="col-span-2">
          <Button type="colored" color="brand" native-type="submit">
            <SaveIcon aria-hidden="true" /> {{ t('detail.propsSave') }}
          </Button>
        </div>
      </form>

      <!-- Players -->
      <div v-else-if="tab === 'players'" class="mt-5 flex max-w-3xl flex-col gap-8">
        <p
          v-if="playersError"
          role="alert"
          class="m-0 rounded-xl border border-red bg-highlight-red px-4 py-3"
        >
          {{ playersError }}
        </p>
        <section v-for="section in SECTIONS" :key="section.list">
          <h3 class="m-0 text-base font-bold text-contrast">{{ t(section.title) }}</h3>
          <ul class="mt-3 flex list-none flex-col gap-2 p-0">
            <li
              v-for="entry in lists[section.list]"
              :key="entry.name"
              class="flex items-center gap-3 rounded-xl border border-surface-5 bg-surface-2 px-4 py-2.5"
            >
              <span class="min-w-0 flex-1 font-semibold">
                {{ entry.name }}
                <span v-if="entry.reason" class="font-normal text-secondary">— {{ entry.reason }}</span>
              </span>
              <Button
                size="sm"
                :aria-label="t('detail.removePlayer', { name: entry.name })"
                @click="removePlayerEntry(section.list, entry.name)"
              >
                ✕
              </Button>
            </li>
          </ul>
          <form class="mt-3 flex flex-wrap gap-3" @submit.prevent="addPlayerEntry(section.list)">
            <div class="min-w-52 flex-1">
              <Input
                :id="`updated-${section.list}`"
                v-model="newNames[section.list]"
                wrapper-class="w-full"
                :placeholder="
                  section.list === 'bannedIps'
                    ? '192.168.1.10'
                    : t('detail.playerNamePlaceholder')
                "
              />
            </div>
            <div v-if="section.list === 'bannedPlayers' || section.list === 'bannedIps'" class="min-w-52 flex-1">
              <Input
                :id="`reason-${section.list}`"
                v-model="reasons[section.list]"
                wrapper-class="w-full"
                :placeholder="t('detail.banReasonPlaceholder')"
              />
            </div>
            <Button
              type="submit"
              native-type="submit"
              :disabled="!newNames[section.list].trim()"
            >
              <PlusIcon aria-hidden="true" /> {{ t('detail.addPlayer') }}
            </Button>
          </form>
        </section>
      </div>

      <!-- Backups -->
      <div v-else-if="tab === 'backups'" class="mt-5 max-w-3xl">
        <div class="flex flex-wrap items-center gap-3">
          <Button
            type="colored"
            color="brand"
            :loading="creatingBackup"
            :disabled="creatingBackup"
            @click="createBackupNow"
          >
            <ArchiveIcon aria-hidden="true" /> {{ creatingBackup ? t('detail.busy') : t('detail.createBackup') }}
          </Button>
          <p v-if="backupCreated" aria-live="polite" class="m-0 text-green">
            {{ t('detail.backupCreated') }}
          </p>
        </div>
        <p class="text-secondary">{{ t('detail.backupAutoNote') }}</p>
        <p
          v-if="backupsError"
          role="alert"
          class="rounded-xl border border-red bg-highlight-red px-4 py-3"
        >
          {{ backupsError }}
        </p>
        <p v-else-if="backups.length === 0" class="text-secondary">
          {{ t('detail.backupsEmpty') }}
        </p>
        <ul v-else class="m-0 mt-4 flex list-none flex-col gap-2 p-0">
          <li
            v-for="backup in backups"
            :key="backup.fileName"
            class="flex flex-wrap items-center gap-3 rounded-xl border border-surface-5 bg-surface-2 px-4 py-3"
          >
            <span class="min-w-0 flex-1">
              <span class="block break-all font-mono text-sm">{{ backup.fileName }}</span>
              <span class="text-sm text-secondary">
                {{ backupKindLabel(backup.kind) }} · {{ readableDate(backup.createdAt) }} ·
                {{ fmtMb(backup.sizeBytes) }}
              </span>
            </span>
            <Button
              size="sm"
              type="outlined"
              color="red"
              :loading="busyBackup === backup.fileName"
              :disabled="state.running || busyBackup !== null"
              @click="restoreBackupNow(backup.fileName)"
            >
              <HistoryIcon aria-hidden="true" /> {{
                armedRestore === backup.fileName
                  ? t('detail.backupRestoreConfirm')
                  : t('detail.backupRestore')
              }}
            </Button>
            <Button
              size="sm"
              :loading="busyBackup === backup.fileName"
              :disabled="busyBackup !== null"
              @click="deleteBackupNow(backup.fileName)"
            >
              <TrashIcon aria-hidden="true" /> {{ t('detail.backupDelete') }}
            </Button>
          </li>
        </ul>
      </div>

      <!-- Browse mods & plugins -->
      <div v-else class="mt-5 flex max-w-3xl flex-col gap-8">
        <p v-if="state.running" class="m-0 text-secondary">
          {{ t('detail.contentStoppedHint') }}
        </p>
        <p
          v-if="contentError"
          role="alert"
          class="m-0 rounded-xl border border-red bg-highlight-red px-4 py-3"
        >
          {{ contentError }}
        </p>

        <section>
          <h3 class="m-0 text-base font-bold text-contrast">{{ t('detail.installedTitle') }}</h3>
          <p v-if="!installedLoaded" class="text-secondary">{{ t('common.loading') }}</p>
          <p v-else-if="installed.length === 0" class="text-secondary">
            {{ t('detail.installedEmpty') }}
          </p>
          <ul v-else class="m-0 mt-3 flex list-none flex-col gap-2 p-0">
            <li
              v-for="item in installed"
              :key="item.fileName"
              class="flex flex-wrap items-center gap-3 rounded-xl border border-surface-5 bg-surface-2 px-4 py-3"
            >
              <span class="min-w-0 flex-1">
                <span class="block truncate font-semibold">{{ item.title || item.fileName }}</span>
                <span class="block break-all font-mono text-xs text-secondary">
                  {{ item.fileName }} · {{ fmtMb(item.sizeBytes) }}
                </span>
                <span v-if="item.updateAvailable" class="block text-sm text-orange">
                  {{ t('detail.updateAvailable', { value: item.latestVersionNumber ?? '' }) }}
                </span>
              </span>
              <Button
                v-if="item.updateAvailable"
                size="sm"
                type="colored"
                color="brand"
                :loading="busyContent === item.fileName"
                :disabled="state.running || busyContent !== null"
                @click="updateInstalled(item.fileName)"
              >
                <RefreshCwIcon aria-hidden="true" /> {{ busyContent === item.fileName ? t('detail.updating') : t('detail.update') }}
              </Button>
              <Button
                size="sm"
                type="outlined"
                color="red"
                :loading="busyContent === item.fileName"
                :disabled="state.running || busyContent !== null"
                @click="removeInstalled(item.fileName)"
              >
                <TrashIcon aria-hidden="true" /> {{ t('detail.remove') }}
              </Button>
            </li>
          </ul>
        </section>

        <section class="rounded-2xl border border-surface-5 bg-surface-2 p-5">
          <h3 class="m-0 text-base font-bold text-contrast">{{ t('detail.mrpackTitle') }}</h3>
          <form class="mt-3 flex flex-col gap-3" novalidate @submit.prevent="doImportMrpack">
            <div>
              <label for="field-mrpack" class="mb-2 block font-semibold text-contrast">
                {{ t('detail.mrpackPath') }}
              </label>
              <Input
                id="field-mrpack"
                v-model="mrpackPath"
                wrapper-class="w-full"
                :placeholder="t('detail.mrpackPathPlaceholder')"
                :disabled="state.running"
                required
              />
            </div>
            <p v-if="mrpackDone" aria-live="polite" class="m-0 text-green">{{ mrpackDone }}</p>
            <div>
              <Button
                type="colored"
                color="brand"
                native-type="submit"
                :loading="importingMrpack"
                :disabled="importingMrpack || state.running || !mrpackPath.trim()"
              >
                <DownloadIcon aria-hidden="true" /> {{ importingMrpack ? t('detail.mrpackImporting') : t('detail.mrpackImport') }}
              </Button>
            </div>
          </form>
        </section>

        <section>
          <form class="flex gap-3" novalidate @submit.prevent="doSearch">
            <div class="min-w-0 flex-1">
              <Input
                id="field-search-mods"
                v-model="searchQuery"
                wrapper-class="w-full"
                :placeholder="t('detail.browseSearchPlaceholder')"
                :aria-label="t('detail.browseSearch')"
              />
            </div>
            <Button
              type="colored"
              color="brand"
              native-type="submit"
              :loading="searching"
              :disabled="searching || !searchQuery.trim()"
            >
              <SearchIcon aria-hidden="true" /> {{ t('detail.browseSearch') }}
            </Button>
          </form>
          <p
            v-if="searchError"
            role="alert"
            class="mt-3 rounded-xl border border-red bg-highlight-red px-4 py-3"
          >
            {{ searchError }}
          </p>
          <p v-else-if="results.length === 0" class="mt-3 text-secondary">
            {{ t('detail.browseEmpty') }}
          </p>
          <ul v-else class="m-0 mt-4 flex list-none flex-col gap-3 p-0">
            <li
              v-for="result in results"
              :key="result.projectId"
              class="rounded-2xl border border-surface-5 bg-surface-2 p-4"
            >
              <div class="flex items-start gap-4">
                <img
                  v-if="result.iconUrl"
                  :src="result.iconUrl"
                  alt=""
                  class="size-12 shrink-0 rounded-xl object-contain"
                  aria-hidden="true"
                />
                <div class="min-w-0 flex-1">
                  <h4 class="m-0 font-bold text-contrast">{{ result.title }}</h4>
                  <p class="m-0 text-sm text-secondary">{{ result.description }}</p>
                  <p class="m-0 mt-1 text-sm text-secondary">
                    {{ result.projectType }} · {{ result.downloads.toLocaleString() }}
                  </p>
                </div>
                <Button size="sm" @click="toggleVersions(result.projectId)">
                  {{ t('detail.browseVersions') }}
                </Button>
              </div>
              <p
                v-if="loadingVersionsFor === result.projectId"
                class="m-0 mt-3 text-secondary"
                aria-live="polite"
              >
                {{ t('common.loading') }}
              </p>
              <p
                v-else-if="versionsErrorByProject[result.projectId]"
                role="alert"
                class="m-0 mt-3 text-sm text-red"
              >
                {{ versionsErrorByProject[result.projectId] }}
              </p>
              <div
                v-else-if="versionsByProject[result.projectId]"
                class="mt-3 flex flex-col gap-2"
              >
                <p
                  v-if="versionsByProject[result.projectId].length === 0"
                  class="m-0 text-secondary"
                >
                  {{ t('detail.browseNoVersions') }}
                </p>
                <div
                  v-for="version in versionsByProject[result.projectId]"
                  :key="version.id"
                  class="flex items-center gap-3 rounded-xl bg-surface-3 px-3 py-2"
                >
                  <span class="min-w-0 flex-1">
                    <span class="font-semibold">{{ version.versionNumber }}</span>
                    <span class="block truncate text-sm text-secondary">
                      {{ readableDate(version.datePublished ?? '') }} ·
                      {{ fmtMb(version.size) }} · {{ version.fileName }}
                    </span>
                  </span>
                  <Button
                    size="sm"
                    type="colored"
                    color="brand"
                    :loading="installingVersionId === version.id"
                    :disabled="state.running || installingVersionId !== null"
                    @click="installFromModrinth(result.projectId, version.id)"
                  >
                    <DownloadIcon aria-hidden="true" /> {{
                      installingVersionId === version.id
                        ? t('detail.browseInstalling')
                        : t('detail.browseInstall')
                    }}
                  </Button>
                </div>
              </div>
            </li>
          </ul>
        </section>
      </div>
    </template>
  </section>
</template>
