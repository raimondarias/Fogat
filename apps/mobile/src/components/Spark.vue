<script setup lang="ts">
import { computed } from 'vue';

const props = defineProps<{ values: number[]; top: number }>();
/** A soft curve through every sample. */
const line = computed(() => {
  const all = props.values.slice(-40);
  if (all.length < 2) return '';
  const points = all.map((v, i) => [(i / (all.length - 1)) * 100, 38 - Math.min(v / props.top, 1) * 34] as const);
  return points.reduce((path, [x, y], i) => {
    const before = points[i - 1];
    if (!before) return `M0,${y.toFixed(1)}`;
    const middle = ((before[0] + x) / 2).toFixed(1);
    return `${path}C${middle},${before[1].toFixed(1)} ${middle},${y.toFixed(1)} ${x.toFixed(1)},${y.toFixed(1)}`;
  }, '');
});
</script>

<template>
  <svg viewBox="0 0 100 40" preserveAspectRatio="none" class="spark" aria-hidden="true">
    <template v-if="line">
      <path :d="`${line}L100,40L0,40Z`" class="under" />
      <path :d="line" fill="none" stroke="var(--brand)" stroke-width="2" stroke-linejoin="round" stroke-linecap="round" vector-effect="non-scaling-stroke" />
    </template>
  </svg>
</template>

<style scoped>
.spark {
  width: 100%;
  height: 3rem;
}
.under {
  fill: var(--brand);
  opacity: 0.14;
}
path {
  transition: d 0.6s var(--ease);
  animation: show 0.5s ease-out;
}
@keyframes show {
  from {
    opacity: 0;
  }
}
</style>
