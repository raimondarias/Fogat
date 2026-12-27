<script setup lang="ts">
/** `null` while there is no percentage to show. */
defineProps<{ percent: number | null; label: string }>();
</script>

<template>
  <div class="bar" role="progressbar" :aria-label="label" aria-valuemin="0" aria-valuemax="100" :aria-valuenow="percent ?? undefined">
    <span :class="percent === null ? 'is-waiting' : ''" :style="percent === null ? {} : { width: `${percent}%` }" />
  </div>
</template>

<style scoped>
.bar {
  height: 0.375rem;
  overflow: hidden;
  border-radius: 999px;
  background: var(--surface-5);
}
.bar > span {
  display: block;
  height: 100%;
  border-radius: 999px;
  background: var(--color-brand);
  transition: width 0.2s ease-out;
}
.is-waiting {
  width: 35%;
  animation: slide 1.2s ease-in-out infinite alternate;
}
@keyframes slide {
  to {
    transform: translateX(calc(var(--way) * 186%));
  }
}
</style>
