<script setup lang="ts">
import { PlayIcon, RefreshCwIcon, StopCircleIcon } from '@orbiont/assets';
import { RouterLink, useRouter } from 'vue-router';

import { farForget, farRetry, type FarDevice, type FarServer } from '../api';
import PhoneIcon from '../assets/phone.svg';
import { devices, farPower, farStatus } from '../composables/devices';
import { confirm } from '../composables/feedback';
import { privateValue } from '../composables/privacy';
import { run } from '../composables/servers';
import { t } from '../i18n';
import { softwareIcon } from '../softwareIcons';
import FarPhase from './FarPhase.vue';
import PixelBanner from './PixelBanner.vue';
import StatusBadge from './StatusBadge.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

/** The servers of the other devices of the same person, next to those of this PC. */
const router = useRouter();

const playersText = (server: FarServer) =>
  server.ready ? t('players.count', { online: server.players.length, max: server.maxPlayers ?? 20 }) : '';

async function forget(device: FarDevice) {
  const { confirmed } = await confirm({
    title: t('devices.forgetTitle', { name: privateValue(device.name) }),
    text: t('devices.forgetText'),
    confirmLabel: t('devices.forget'),
    danger: true,
  });
  if (confirmed) await run(() => farForget(device.id));
}
</script>

<template>
  <section v-for="device in devices" :key="device.id" class="mt-8" :aria-labelledby="`device-${device.id}`">
    <div class="flex flex-wrap items-center gap-3">
      <PhoneIcon class="size-6 shrink-0 text-secondary" aria-hidden="true" />
      <div class="min-w-40 flex-1">
        <h2 :id="`device-${device.id}`" class="m-0 truncate text-lg font-bold text-contrast" dir="auto">{{ privateValue(device.name) }}</h2>
        <FarPhase :phase="device.phase" class="text-secondary" aria-live="polite" />
      </div>
      <Button v-if="device.phase === 'away' || device.phase === 'noNetwork'" @click="run(farRetry)">
        <RefreshCwIcon aria-hidden="true" /> {{ t('common.retry') }}
      </Button>
      <Button @click="forget(device)">{{ t('devices.forget') }}</Button>
    </div>

    <p v-if="device.phase === 'online' && !device.servers.length" class="panel mt-4 text-secondary">{{ t('devices.empty') }}</p>
    <!-- Without it there, what is known about them may be old. -->
    <ul v-else-if="device.phase === 'online'" class="m-0 mt-4 grid list-none grid-cols-2 gap-4 p-0">
      <li v-for="server in device.servers" :key="server.id" class="banner-card">
        <div class="banner h-24"><PixelBanner :scene="server.kind" animated /></div>
        <div class="flex flex-1 flex-col p-4 pt-0">
          <span class="card-icon"><img :src="softwareIcon(server.kind)" alt="" class="size-10 object-contain" /></span>
          <h3 class="m-0 mt-2 truncate text-lg font-bold">
            <RouterLink :to="`/device/${device.id}/${server.id}`" class="row-link text-contrast no-underline" dir="auto">{{ server.name }}</RouterLink>
          </h3>
          <p class="m-0 text-sm text-secondary">{{ server.kind }} {{ server.version }}</p>
          <div class="mt-3 flex min-h-9 items-center gap-3">
            <div class="min-w-0 flex-1">
              <StatusBadge :status="farStatus(device.id, server)" />
              <p v-if="playersText(server)" class="m-0 ps-4 text-sm text-secondary">{{ playersText(server) }}</p>
            </div>
            <div class="relative flex shrink-0 gap-2">
              <Button
                v-if="farStatus(device.id, server) === 'stopped'"
                type="colored"
                :disabled="server.busy"
                :aria-label="`${t('actions.start')}: ${server.name}`"
                @click="farPower(device.id, server.id, 'start')"
              >
                <PlayIcon aria-hidden="true" /> {{ t('actions.start') }}
              </Button>
              <Button
                v-else-if="server.running"
                :loading="farStatus(device.id, server) === 'stopping'"
                :aria-label="`${t('actions.stop')}: ${server.name}`"
                @click="farPower(device.id, server.id, 'stop')"
              >
                <StopCircleIcon aria-hidden="true" /> {{ t('actions.stop') }}
              </Button>
              <Button v-else :aria-label="`${t('shared.open')}: ${server.name}`" @click="router.push(`/device/${device.id}/${server.id}`)">{{ t('shared.open') }}</Button>
            </div>
          </div>
        </div>
      </li>
    </ul>
  </section>
</template>

<style scoped>
.card-icon {
  position: relative;
  display: inline-flex;
  align-self: flex-start;
  margin-top: -1.75rem;
  border-radius: 0.875rem;
  background: var(--surface-2);
  padding: 0.375rem;
}
.row-link::after {
  position: absolute;
  inset: 0;
  z-index: 0;
  border-radius: 1rem;
  content: '';
}
.row-link:focus-visible {
  outline: none;
}
.row-link:focus-visible::after {
  outline: 1px solid var(--color-brand);
  outline-offset: -1px;
}
</style>
