<script setup lang="ts">
import { InfoIcon, TriangleAlertIcon } from '@orbiont/assets';

/** Message inside a page, with optional actions on the right. */
const props = withDefaults(defineProps<{ kind?: 'info' | 'warning' | 'error' }>(), {
  kind: 'info',
});
</script>

<template>
  <div
    class="flex flex-wrap items-center gap-x-4 gap-y-3 max-md:gap-x-3 rounded-xl border px-4 py-3"
    :class="props.kind === 'error' ? 'border-red bg-highlight-red' : 'border-surface-5 bg-surface-3'"
    :role="props.kind === 'error' ? 'alert' : undefined"
  >
    <component
      :is="props.kind === 'info' ? InfoIcon : TriangleAlertIcon"
      class="size-icon-sm shrink-0"
      :class="{ info: 'text-secondary', warning: 'text-orange', error: 'text-red' }[props.kind]"
      aria-hidden="true"
    />
    <div class="min-w-48 flex-1 max-md:min-w-0 max-md:basis-3/4"><slot /></div>
    <div v-if="$slots.actions" class="flex shrink-0 gap-2"><slot name="actions" /></div>
  </div>
</template>
