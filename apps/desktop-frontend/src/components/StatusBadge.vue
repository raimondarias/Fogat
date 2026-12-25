<script setup lang="ts">
import type { Status } from '../composables/servers';
import { statusKey } from '../composables/servers';
import { t } from '../i18n';

defineProps<{ status: Status; dotOnly?: boolean }>();

const colors: Record<Status, string> = {
  notInstalled: 'bg-gray',
  needsEula: 'bg-orange',
  stopped: 'bg-gray',
  asleep: 'bg-blue',
  starting: 'bg-orange animate-pulse motion-reduce:animate-none',
  running: 'bg-green',
  stopping: 'bg-orange animate-pulse motion-reduce:animate-none',
  installing: 'bg-orange animate-pulse motion-reduce:animate-none',
};
</script>

<template>
  <span class="inline-flex shrink-0 items-center gap-2 whitespace-nowrap text-sm font-medium">
    <span class="size-2 shrink-0 rounded-full" :class="colors[status]" aria-hidden="true" />
    <span :class="dotOnly ? 'sr-only' : ''">{{ t(statusKey[status]) }}</span>
  </span>
</template>
