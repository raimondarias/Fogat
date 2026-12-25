<script setup lang="ts">
import { computed } from 'vue';

const props = defineProps<{ values: number[]; top: number }>();
const line = computed(() => {
  const all = props.values;
  if (all.length < 2) return '';
  return all.map((v, i) => `${(i / (all.length - 1)) * 100},${29 - Math.min(v / props.top, 1) * 28}`).join(' ');
});
</script>

<template>
  <svg viewBox="0 0 100 30" preserveAspectRatio="none" class="spark" aria-hidden="true">
    <polyline v-if="line" :points="line" fill="none" stroke="var(--brand)" stroke-width="2" stroke-linejoin="round" vector-effect="non-scaling-stroke" />
  </svg>
</template>

<style scoped>
.spark {
  width: 100%;
  height: 2rem;
}
</style>
