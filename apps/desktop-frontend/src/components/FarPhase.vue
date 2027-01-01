<script setup lang="ts">
import type { FarDevice } from '../api';
import { t, type TextKey } from '../i18n';

defineProps<{ phase: FarDevice['phase'] }>();

const LOOK: Record<FarDevice['phase'], { color: string; text: TextKey }> = {
  online: { color: 'bg-green', text: 'phones.connected' },
  connecting: { color: 'bg-orange animate-pulse motion-reduce:animate-none', text: 'devices.connecting' },
  away: { color: 'bg-gray', text: 'devices.away' },
  noNetwork: { color: 'bg-gray', text: 'devices.noNetwork' },
};
</script>

<template>
  <span class="inline-flex items-center gap-2 text-sm">
    <span class="size-2 shrink-0 rounded-full" :class="LOOK[phase].color" aria-hidden="true" />
    <span>{{ t(LOOK[phase].text) }}</span>
  </span>
</template>
