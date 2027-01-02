<script setup lang="ts">
import {
  FolderOpenIcon,
  PlayIcon,
  RefreshCwIcon,
  SkullIcon,
  StopCircleIcon,
  UsersIcon,
} from '@orbiont/assets';
import { computed, ref, watch } from 'vue';
import { RouterLink, useRoute, useRouter } from 'vue-router';

import { acceptEula, farRetry, openServerFolder, storageStatus, useServerJar } from '../api';
import PhoneIcon from '../assets/phone.svg';
import CopyField from '../components/CopyField.vue';
import FarPhase from '../components/FarPhase.vue';
import FarPlayers from '../components/FarPlayers.vue';
import InstallScreen from '../components/InstallScreen.vue';
import PixelBanner from '../components/PixelBanner.vue';
import ServerMenu from '../components/ServerMenu.vue';
import EulaCheckbox from '../components/EulaCheckbox.vue';
import Notice from '../components/Notice.vue';
import TabBar from '../components/TabBar.vue';
import StatusBadge from '../components/StatusBadge.vue';
import { configTabsOf, isMojangs, isConfigTab, isHorizon, isNative, isSoulshale, menuLook, openable, tabLook, tabOf, type ServerTab } from '../composables/serverTabs';
import { may, useFar } from '../composables/devices';
import { confirm } from '../composables/feedback';
import { pickOwnJar } from '../composables/ownJar';
import { privateValue } from '../composables/privacy';
import { isBehind } from '../composables/restart';
import {
  forceStop,
  install,
  loaded,
  pending,
  refreshStates,
  restart,
  run,
  slowStops,
  start,
  stop,
  useServer,
} from '../composables/servers';
import { hasOwnJar } from '../editions';
import { isFar, isShared } from '../farCalls';
import { formatTime, formatRam, t, tBackend } from '../i18n';
import { softwareIcon } from '../softwareIcons';
import AccessTab from './server/AccessTab.vue';
import AddonsTab from './server/AddonsTab.vue';
import BackupsTab from './server/BackupsTab.vue';
import ConsoleTab from './server/ConsoleTab.vue';
import ContentTab from './server/ContentTab.vue';
import DatapacksTab from './server/DatapacksTab.vue';
import FriendsTab from './server/FriendsTab.vue';
import WorldsTab from './server/WorldsTab.vue';
import FilesTab from './server/FilesTab.vue';
import GamerulesTab from './server/GamerulesTab.vue';
import MetricsTab from './server/MetricsTab.vue';
import PropertiesTab from './server/PropertiesTab.vue';
import NetworkTab from './server/NetworkTab.vue';
import PlayersTab from './server/PlayersTab.vue';
import SchedulesTab from './server/SchedulesTab.vue';
import StartupTab from './server/StartupTab.vue';
import SettingsTab from './server/SettingsTab.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

const route = useRoute();
const router = useRouter();
const id = computed(() => Number(route.params.id));
const { record, state, status } = useServer(() => id.value);
/** In another device. What is done here is done there. */
const far = computed(() => isFar(id.value));
const { host, server: farServer, online } = useFar(() => id.value);
const reachable = computed(() => !far.value || online.value);
const owns = computed(() => !isShared(id.value));
const acceptsEula = ref(false);
const bedrock = computed(() => isMojangs(record.value?.kind));
const native = computed(() => isNative(record.value?.kind));
/** Bedrock's licence has to be accepted before downloading it. */
const needsLicence = computed(() => bedrock.value && state.value?.eula !== true);
const slowStop = computed(() => Boolean(state.value?.running && slowStops.value[id.value]));

/** The section lives in the address; the sidebar links to it. */
const tab = computed(() => openable(tabOf(route.query.tab), id.value, record.value?.kind));
const component = computed(
  () =>
    ({
      console: ConsoleTab,
      metrics: MetricsTab,
      players: far.value ? FarPlayers : PlayersTab,
      content: record.value?.kind === 'Bedrock' ? AddonsTab : ContentTab,
      addons: AddonsTab,
      datapacks: DatapacksTab,
      worlds: WorldsTab,
      files: FilesTab,
      properties: PropertiesTab,
      startup: StartupTab,
      schedules: SchedulesTab,
      access: AccessTab,
      backups: BackupsTab,
      friends: FriendsTab,
      settings: SettingsTab,
      gamerules: GamerulesTab,
      network: NetworkTab,
    })[tab.value],
);

const facts = computed(() => {
  const now = farServer.value;
  if (!now?.running) return [];
  const memory = now.memoryMb === null ? '' : now.memoryLimitMb ? `${formatRam(now.memoryMb)} / ${formatRam(now.memoryLimitMb)}` : formatRam(now.memoryMb);
  return [now.ready ? t('players.count', { online: now.players.length, max: now.maxPlayers ?? 20 }) : '', now.cpu === null ? '' : `CPU ${Math.round(now.cpu)} %`, memory && `RAM ${memory}`].filter(Boolean);
});

const configTabs = computed(() =>
  configTabsOf(id.value, record.value?.kind).map((value) => {
    const { label, icon } = tabLook(value, record.value?.kind ?? '');
    return { value, label: t(label), icon };
  }),
);
/** A push that the unsaved-changes question cancels leaves the tab as it was. */
const openConfig = (value: ServerTab) => router.push({ query: { tab: value } });

watch(id, () => {
  acceptsEula.value = false;
});

// The pages that show how much the folder takes ask for a recent measure.
watch(
  [id, tab],
  () => {
    if (far.value) return;
    if (tab.value === 'metrics' || isConfigTab(tab.value)) void storageStatus(id.value, true).catch(() => {});
  },
  { immediate: true },
);

async function onForceStop() {
  const { confirmed } = await confirm({
    title: t('force.title'),
    text: t('force.text'),
    confirmLabel: t('actions.force'),
    danger: true,
  });
  if (confirmed) await forceStop(id.value);
}

async function onAcceptEula() {
  if (!acceptsEula.value) return;
  const target = id.value;
  if (!(await run(() => acceptEula(target)))) return;
  await refreshStates();
  void start(target);
}

/** Its own server.jar did not get here, or it was not the right one. */
async function chooseJar() {
  const target = id.value;
  await run(async () => {
    const found = await pickOwnJar();
    if (found) await useServerJar(target, found.path, '');
  });
}

async function onInstall() {
  const target = id.value;
  if (needsLicence.value && !(acceptsEula.value && (await run(() => acceptEula(target))))) return;
  void install(target);
}
</script>

<template>
  <p v-if="!loaded" class="text-secondary" aria-live="polite">{{ t('common.loading') }}</p>

  <div v-else-if="!record || !state" class="flex flex-1 flex-col items-center justify-center pb-16 text-center">
    <h1 class="page-title">{{ t('detail.notFound') }}</h1>
    <RouterLink to="/" class="link-button mt-3 !self-center">{{ t('detail.back') }}</RouterLink>
  </div>

  <template v-else>
    <!-- Leaving does not stop it: coming back shows it again until it ends. -->
    <InstallScreen v-if="status === 'installing'" :server="record" @leave="router.push('/')" />
    <header class="relative shrink-0 overflow-hidden rounded-2xl border border-solid border-surface-5 bg-surface-2">
      <div class="banner h-20 short:h-12"><PixelBanner :scene="record.kind" animated class="absolute inset-0" /></div>
      <div class="relative flex flex-wrap items-center gap-x-4 gap-y-3 px-4 py-3 short:py-2">
      <img :src="softwareIcon(record.kind)" alt="" class="-mt-9 size-16 shrink-0 self-start rounded-2xl bg-surface-2 object-contain p-1.5 short:-mt-6 short:size-14" />
      <div class="min-w-48 flex-1">
        <h1 class="page-title !text-xl" dir="auto">{{ record.name }}</h1>
        <p class="m-0 mt-0.5 flex flex-wrap items-center gap-x-3 text-sm text-secondary">
          <StatusBadge v-if="reachable" :status="status" class="text-primary" aria-live="polite" />
          <span v-if="host" class="inline-flex items-center gap-1.5" dir="auto"><component :is="owns ? PhoneIcon : UsersIcon" class="size-4" aria-hidden="true" />{{ privateValue(host.name) }}</span>
          <span>{{ record.kind }} {{ record.version }}</span>
          <template v-if="online"><span v-for="fact in facts" :key="fact">{{ fact }}</span></template>
          <span v-if="!native && !far">{{ formatRam(record.ramMb) }}</span>
        </p>
      </div>
      <div v-if="reachable" class="flex flex-wrap gap-2">
        <Button
          v-if="state.installed && !far"
          icon-only
          :aria-label="t('detail.openFolder')"
          :title="t('detail.openFolder')"
          @click="run(() => openServerFolder(id))"
        >
          <FolderOpenIcon aria-hidden="true" />
        </Button>
        <template v-if="state.running && may(id, 'power')">
          <Button v-if="slowStop || status === 'stopping'" type="colored" color="red" @click="onForceStop">
            <SkullIcon aria-hidden="true" /> {{ t('actions.force') }}
          </Button>
          <Button v-if="status !== 'stopping'" :loading="pending[id] !== undefined || state.busy" :disabled="!state.ready" @click="restart(id)">
            <RefreshCwIcon aria-hidden="true" /> {{ t('actions.restart') }}
          </Button>
          <Button :loading="pending[id] !== undefined || state.busy" @click="stop(id)">
            <StopCircleIcon aria-hidden="true" />
            {{ status === 'stopping' ? t('status.stopping') : t('actions.stop') }}
          </Button>
        </template>
        <Button v-if="status === 'asleep'" :disabled="state.busy" @click="stop(id)">
          <StopCircleIcon aria-hidden="true" /> {{ t('actions.turnOff') }}
        </Button>
        <Button
          v-if="!state.running && may(id, 'power') && ['stopped', 'asleep', 'starting'].includes(status)"
          type="colored"
          :loading="status === 'starting' || state.busy"
          @click="start(id)"
        >
          <PlayIcon aria-hidden="true" /> {{ t(status === 'asleep' ? 'actions.wake' : 'actions.start') }}
        </Button>
        <ServerMenu v-if="!far" :key="id" :server-id="id" />
      </div>
      </div>
    </header>

    <Notice v-if="!reachable && host" kind="warning" class="mt-6">
      <FarPhase :phase="host.phase" :shared="owns ? undefined : host.name" />
      <template #actions><Button :loading="host.phase === 'connecting'" @click="run(farRetry)">{{ t('common.retry') }}</Button></template>
    </Notice>
    <Notice v-if="online && farServer?.problem" kind="error" class="mt-6">{{ tBackend(farServer.problem) }}</Notice>
    <CopyField v-if="online && farServer?.address" :value="farServer.address" class="mt-4" />

    <!-- Not installed yet, or its installation did not finish -->
    <template v-if="!reachable" />
    <section v-else-if="!state.installed && owns" class="panel mt-8 max-w-xl">
      <h2 class="panel-title">{{ t('install.title') }}</h2>
      <p class="m-0 mt-1 leading-relaxed text-secondary">
        {{ t(bedrock ? 'install.textBedrock' : isHorizon(record.kind) ? 'install.textHorizon' : isSoulshale(record.kind) ? 'install.textSoulshale' : 'install.text', { kind: record.kind, version: record.version }) }}
      </p>
      <template v-if="needsLicence">
        <EulaCheckbox v-model="acceptsEula" bedrock class="mt-4" />
        <p class="m-0 ms-7 mt-2 text-sm text-secondary">{{ t('eula.first') }}</p>
      </template>
      <Button v-if="hasOwnJar(record)" class="me-2 mt-4" :disabled="status === 'installing'" @click="chooseJar">{{ t('create.customPick') }}</Button>
      <Button
        type="colored"
        class="mt-4"
        :disabled="status === 'installing' || (needsLicence && !acceptsEula)"
        @click="onInstall"
      >
        {{ t('install.button') }}
      </Button>
    </section>

    <template v-else-if="state.installed">
      <form v-if="status === 'needsEula' && owns" class="panel mt-6" @submit.prevent="onAcceptEula">
        <h2 class="panel-title">{{ t('eula.title') }}</h2>
        <p class="m-0 mb-4 mt-1 leading-relaxed text-secondary">{{ t('eula.text') }}</p>
        <EulaCheckbox v-model="acceptsEula" :bedrock="bedrock" />
        <Button type="colored" native-type="submit" class="mt-4" :disabled="!acceptsEula">
          <PlayIcon aria-hidden="true" /> {{ t('eula.button') }}
        </Button>
      </form>
      <Notice v-if="state.crashedAt && status === 'stopped'" kind="error" class="mt-6">
        {{ t('crash.text', { time: formatTime(state.crashedAt) }) }}
        <template #actions>
          <Button v-if="may(id, 'console') && tab !== 'console'" @click="router.push({ query: { tab: 'console' } })">{{ t('crash.console') }}</Button>
          <Button v-if="!far && tab !== 'startup'" @click="router.push({ query: { tab: 'startup' } })">{{ t('crash.startup') }}</Button>
        </template>
      </Notice>
      <Notice v-if="status === 'asleep' && (tab === 'console' || tab === 'friends')" class="mt-6">{{ t('sleep.now') }}</Notice>
      <Notice v-if="isBehind(id) && may(id, 'power') && !slowStop && status !== 'stopping'" class="mt-6">
        {{ t('restart.pending') }}
        <template #actions>
          <Button :loading="pending[id] !== undefined || state.busy" :disabled="!state.ready" @click="restart(id)">
            <RefreshCwIcon aria-hidden="true" /> {{ t('actions.restart') }}
          </Button>
        </template>
      </Notice>
      <Notice v-if="slowStop" kind="warning" class="mt-6">{{ t('force.hint') }}</Notice>

      <section class="mt-6 flex min-h-0 flex-1 flex-col short:mt-4" :aria-labelledby="`section-${id}`">
        <h2 :id="`section-${id}`" :class="tab === 'console' ? 'sr-only' : 'm-0 mb-4 text-lg font-bold text-contrast'">
          {{ t(menuLook(tab, record.kind).label) }}
        </h2>
        <TabBar
          v-if="isConfigTab(tab)"
          :model-value="tab"
          :tabs="configTabs"
          :label="t('tabs.configuration')"
          class="mb-4"
          @update:model-value="openConfig"
        />
        <Transition name="page" mode="out-in">
          <div
            :key="`${id}-${tab}`"
            class="flex min-h-0 flex-1 flex-col"
            :role="isConfigTab(tab) ? 'tabpanel' : undefined"
            :aria-label="isConfigTab(tab) ? t(tabLook(tab, record.kind).label) : undefined"
          >
            <component :is="component" :server-id="id" />
          </div>
        </Transition>
      </section>
    </template>
  </template>
</template>
