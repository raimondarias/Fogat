<script setup lang="ts">
import { computed } from 'vue';

/** Ten hearts or drumsticks, each one worth two points. Drawn for Fogat. */
const props = defineProps<{ kind: 'health' | 'food'; value: number; label: string }>();
const PATHS = {
  health: 'M8 14 2.6 8.6a3.6 3.6 0 0 1 5.1-5.1l.3.3.3-.3a3.6 3.6 0 0 1 5.1 5.1Z',
  food: 'M10.2 1.6a4.3 4.3 0 0 1 4.2 4.2c0 2.8-3 5-6.2 4.7l-1.6 1.6a1.8 1.8 0 1 1-2.3 2.3 1.8 1.8 0 1 1-.4-3.1l1.6-1.6c-.4-3.3 1.8-8.1 4.7-8.1Z',
};
const points = computed(() => Math.max(0, Math.min(20, Math.ceil(props.value))));
/** 1 is full, 0.5 half and 0 empty. */
const icons = computed(() =>
  Array.from({ length: 10 }, (_, index) => Math.max(0, Math.min(1, (points.value - index * 2) / 2))),
);
</script>

<template>
  <div>
    <p class="m-0 mb-1 text-sm text-secondary">{{ label }}</p>
    <div class="flex gap-0.5" role="img" :aria-label="`${label}: ${points} / 20`">
      <span v-for="(full, index) in icons" :key="index" class="relative size-4">
        <svg viewBox="0 0 16 16" class="absolute inset-0 size-4" aria-hidden="true">
          <path :d="PATHS[kind]" fill="var(--surface-5)" />
        </svg>
        <svg
          viewBox="0 0 16 16"
          class="absolute inset-0 size-4"
          :class="kind === 'health' ? 'text-red' : 'text-orange'"
          :style="{ clipPath: `inset(0 ${100 - full * 100}% 0 0)` }"
          aria-hidden="true"
        >
          <path :d="PATHS[kind]" fill="currentColor" />
        </svg>
      </span>
    </div>
  </div>
</template>
