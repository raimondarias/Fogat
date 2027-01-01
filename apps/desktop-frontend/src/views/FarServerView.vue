<script setup lang="ts">
import { PlayIcon, RefreshCwIcon, SkullIcon, StopCircleIcon, TerminalSquareIcon, UsersIcon } from '@orbiont/assets';
import { listen } from '@tauri-apps/api/event';
import { computed, onUnmounted, ref, watch } from 'vue';
import { RouterLink, useRoute } from 'vue-router';

import { farAsk, farRetry, type ConsoleLine } from '../api';
import PhoneIcon from '../assets/phone.svg';
import ConsolePane, { type ConsoleFeed } from '../components/ConsolePane.vue';
import CopyField from '../components/CopyField.vue';
import FarPhase from '../components/FarPhase.vue';
import FarPlayers from '../components/FarPlayers.vue';
import Notice from '../components/Notice.vue';
import PixelBanner from '../components/PixelBanner.vue';
import StatusBadge from '../components/StatusBadge.vue';
import TabBar from '../components/TabBar.vue';
import { farPower, useFarServer } from '../composables/devices';
import { confirm } from '../composables/feedback';
import { privateValue } from '../composables/privacy';
import { run } from '../composables/servers';
import { formatRam, formatTime, t, tBackend } from '../i18n';
import { softwareIcon } from '../softwareIcons';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

/** A server of another device. What is done here is done there. */
const route = useRoute();
const device = computed(() => Number(route.params.device));
const id = computed(() => Number(route.params.server));
const { host, record, status, online } = useFarServer(
  () => device.value,
  () => id.value,
);

const tab = ref<'console' | 'players'>('console');
const tabs = computed(() => [
  { value: 'console' as const, label: t('tabs.console'), icon: TerminalSquareIcon },
  { value: 'players' as const, label: t('tabs.players'), icon: UsersIcon },
]);

const facts = computed(() => {
  const server = record.value;
  if (!server?.running) return [];
  const memory = server.memoryMb === null ? '' : server.memoryLimitMb ? `${formatRam(server.memoryMb)} / ${formatRam(server.memoryLimitMb)}` : formatRam(server.memoryMb);
  return [
    server.ready ? t('players.count', { online: server.players.length, max: server.maxPlayers ?? 20 }) : '',
    server.cpu === null ? '' : `CPU ${Math.round(server.cpu)} %`,
    memory && `RAM ${memory}`,
  ].filter(Boolean);
});

/** Each time it is back its console starts again: what it printed meanwhile was not heard. */
const visit = ref(0);
watch([online, device, id], ([there]) => there && visit.value++);

function feedOf(from: number, server: number): ConsoleFeed {
  return {
    listen: (tell) =>
      listen<{ device: number; server: number; lines: ConsoleLine[] }>('far-console', ({ payload }) => {
        if (payload.device === from && payload.server === server) tell(payload.lines);
      }),
    history: () => farAsk<ConsoleLine[]>(from, { do: 'console', server }),
    send: (text) => farAsk(from, { do: 'command', server, text }),
  };
}
const feed = computed(() => feedOf(device.value, id.value));
function leave(from = device.value) {
  void farAsk(from, { do: 'leaveConsole' }).catch(() => {});
}
watch(tab, (now) => now !== 'console' && leave());
watch(device, (_, before) => leave(before));
onUnmounted(() => leave());

async function onForceStop() {
  const { confirmed } = await confirm({ title: t('force.title'), text: t('force.text'), confirmLabel: t('actions.force'), danger: true });
  if (confirmed) await farPower(device.value, id.value, 'kill');
}
</script>

<template>
  <div v-if="!host || (online && !record)" class="flex flex-1 flex-col items-center justify-center pb-16 text-center">
    <h1 class="page-title">{{ t('detail.notFound') }}</h1>
    <RouterLink to="/" class="link-button mt-3 !self-center">{{ t('detail.back') }}</RouterLink>
  </div>

  <template v-else>
    <header v-if="record" class="relative shrink-0 overflow-hidden rounded-2xl border border-solid border-surface-5 bg-surface-2">
      <div class="banner h-20 short:h-12"><PixelBanner :scene="record.kind" animated class="absolute inset-0" /></div>
      <div class="relative flex flex-wrap items-center gap-x-4 gap-y-3 px-4 py-3 short:py-2">
        <img :src="softwareIcon(record.kind)" alt="" class="-mt-9 size-16 shrink-0 self-start rounded-2xl bg-surface-2 object-contain p-1.5 short:-mt-6 short:size-14" />
        <div class="min-w-48 flex-1">
          <h1 class="page-title !text-xl" dir="auto">{{ record.name }}</h1>
          <p class="m-0 mt-0.5 flex flex-wrap items-center gap-x-3 text-sm text-secondary">
            <StatusBadge v-if="online && status" :status="status" class="text-primary" aria-live="polite" />
            <span class="inline-flex items-center gap-1.5" dir="auto"><PhoneIcon class="size-4" aria-hidden="true" />{{ privateValue(host.name) }}</span>
            <span>{{ record.kind }} {{ record.version }}</span>
            <template v-if="online"><span v-for="fact in facts" :key="fact">{{ fact }}</span></template>
          </p>
        </div>
        <div v-if="online" class="flex flex-wrap gap-2">
          <template v-if="record.running">
            <Button v-if="status === 'stopping'" type="colored" color="red" @click="onForceStop"><SkullIcon aria-hidden="true" /> {{ t('actions.force') }}</Button>
            <Button v-else :disabled="!record.ready || record.busy" @click="farPower(device, id, 'restart')"><RefreshCwIcon aria-hidden="true" /> {{ t('actions.restart') }}</Button>
            <Button :loading="status === 'stopping' || record.busy" @click="farPower(device, id, 'stop')">
              <StopCircleIcon aria-hidden="true" /> {{ status === 'stopping' ? t('status.stopping') : t('actions.stop') }}
            </Button>
          </template>
          <Button v-else-if="status === 'stopped' || status === 'starting'" type="colored" :loading="status === 'starting' || record.busy" @click="farPower(device, id, 'start')">
            <PlayIcon aria-hidden="true" /> {{ t('actions.start') }}
          </Button>
        </div>
      </div>
    </header>

    <Notice v-if="!online" kind="warning" class="mt-6">
      <FarPhase :phase="host.phase" />
      <template #actions><Button :loading="host.phase === 'connecting'" @click="run(farRetry)">{{ t('common.retry') }}</Button></template>
    </Notice>

    <template v-else-if="record">
      <Notice v-if="status === 'notInstalled' || status === 'needsEula'" class="mt-6">{{ t('devices.setUp') }}</Notice>
      <Notice v-if="record.problem" kind="error" class="mt-6">{{ tBackend(record.problem) }}</Notice>
      <Notice v-if="record.crashedAt && status === 'stopped'" kind="error" class="mt-6">{{ t('crash.text', { time: formatTime(record.crashedAt) }) }}</Notice>
      <CopyField v-if="record.address" :value="record.address" class="mt-4" />

      <section v-if="record.installed" class="mt-6 flex min-h-0 flex-1 flex-col short:mt-4">
        <TabBar v-model="tab" :tabs="tabs" :label="record.name" class="mb-4" />
        <ConsolePane v-if="tab === 'console'" :key="`${device}-${id}-${visit}`" :feed="feed" :running="record.running" />
        <FarPlayers v-else :key="`${device}-${id}`" :device="device" :server="record" />
      </section>
    </template>
  </template>
</template>
