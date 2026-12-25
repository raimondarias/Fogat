<script setup lang="ts">
import { onUnmounted, ref, watch } from 'vue';

import { calm } from '../motion';

/** A number that runs to its new value instead of jumping. */
const props = defineProps<{ value: number; format: (value: number) => string }>();
const shown = ref(props.value);
let frame = 0;
watch(
  () => props.value,
  (to) => {
    cancelAnimationFrame(frame);
    if (calm()) return (shown.value = to);
    const from = shown.value;
    const start = performance.now();
    const step = (now: number) => {
      const part = Math.min((now - start) / 600, 1);
      shown.value = from + (to - from) * (1 - (1 - part) ** 3);
      if (part < 1) frame = requestAnimationFrame(step);
    };
    frame = requestAnimationFrame(step);
  },
);
onUnmounted(() => cancelAnimationFrame(frame));
</script>

<template><span>{{ format(shown) }}</span></template>
