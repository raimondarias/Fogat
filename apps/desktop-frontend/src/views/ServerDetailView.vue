<script setup lang="ts">
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { FolderOpenIcon } from '@orbiont/assets';
import { nextTick, onMounted, onUnmounted, ref, watch } from 'vue';
import { RouterLink, useRoute } from 'vue-router';

import {
  acceptEula,
  addPlayer,
  getProperties,
  getServerState,
  installServer,
  listPlayers,
  listServers,
  errorMessage,
  openServerFolder,
  removePlayer,
  restartServer,
  saveProperties,
  sendConsoleCommand,
  startServer,
  stopServer,
  updateServerRam,
  type PlayerEntry,
  type PlayerList,
  type ServerRecord,
  type ServerState,
} from '../api';
import Select from '../components/Select.vue';
import { t } from '../i18n';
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
const tab = ref<'properties' | 'players'>('properties');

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
          <div class="w-44">
            <Input
              id="field-ram-server"
              v-model="ramDraft"
              wrapper-class="w-full"
              type="number"
              inputmode="numeric"
              :min="1"
              :disabled="state.running"
              required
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
          {{ t('detail.ramSave') }}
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
            {{ t('detail.eulaButton') }}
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
            {{ t('detail.start') }}
          </Button>
        </template>
        <template v-else>
          <Button :loading="busyWith === 'stop'" :disabled="busyWith !== null" @click="stopNow(false)">
            {{ t('detail.stop') }}
          </Button>
          <Button :loading="busyWith === 'restart'" :disabled="busyWith !== null" @click="restartNow">
            {{ t('detail.restart') }}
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
            {{ t('detail.propsSave') }}
          </Button>
        </div>
      </form>

      <!-- Players -->
      <div v-else class="mt-5 flex max-w-3xl flex-col gap-8">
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
                :id="`motivo-${section.list}`"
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
              {{ t('detail.addPlayer') }}
            </Button>
          </form>
        </section>
      </div>
    </template>
  </section>
</template>
