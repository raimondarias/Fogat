<script setup lang="ts">
import { RefreshCwIcon } from '@orbiont/assets';

import { farForget, farRetry, type FarDevice } from '../api';
import PhoneIcon from '../assets/phone.svg';
import { devices } from '../composables/devices';
import { confirm } from '../composables/feedback';
import { privateValue } from '../composables/privacy';
import { run } from '../composables/servers';
import { t } from '../i18n';
import FarCards from './FarCards.vue';
import FarPhase from './FarPhase.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

/** The servers of the other devices of the same person, next to those of this PC. */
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
    <FarCards v-else-if="device.phase === 'online'" :device="device.id" class="mt-4" />
  </section>
</template>
