<script setup lang="ts" generic="T extends string">
import { t } from '../i18n';

/** Several can be active; none means everything. Look adapted from Orbiont. */
defineProps<{
  options: { id: T; label: string; count: number }[];
  label: string;
  /** For the one that means everything. */
  all?: { label: string; count: number };
}>();
const selected = defineModel<T[]>({ required: true });

function toggle(id: T) {
  selected.value = selected.value.includes(id)
    ? selected.value.filter((other) => other !== id)
    : [...selected.value, id];
}
</script>

<template>
  <div class="flex flex-wrap items-center gap-1.5" role="group" :aria-label="label">
    <button type="button" class="pill" :aria-pressed="!selected.length" @click="selected = []">
      {{ all?.label ?? t('common.all') }}
      <span v-if="all?.count" class="pill-count">{{ all.count }}</span>
    </button>
    <button
      v-for="option in options"
      :key="option.id"
      type="button"
      class="pill"
      :aria-pressed="selected.includes(option.id)"
      @click="toggle(option.id)"
    >
      {{ option.label }}
      <span v-if="option.count" class="pill-count" :class="`is-${option.id}`">{{ option.count }}</span>
    </button>
  </div>
</template>

<style scoped>
.pill {
  display: inline-flex;
  align-items: center;
  gap: 0.4rem;
  border: 1px solid var(--surface-5);
  border-radius: 0.75rem;
  background: transparent;
  padding: 0.3rem 0.65rem;
  white-space: nowrap;
  color: var(--color-text-default);
  font: inherit;
  font-size: 0.875rem;
  font-weight: 450;
  line-height: 1.25rem;
  cursor: pointer;
  transition:
    background-color 0.1s,
    border-color 0.1s,
    transform 0.1s;
}
.pill:hover {
  background: var(--surface-3);
}
.pill:active {
  transform: scale(0.97);
}
.pill[aria-pressed='true'] {
  border-color: var(--color-brand);
  background: var(--color-brand-highlight);
  color: var(--color-text-primary);
}
.pill-count {
  font-size: 0.75rem;
  font-weight: 590;
  font-variant-numeric: tabular-nums;
}
.is-error {
  color: var(--color-red);
}
.is-warn {
  color: var(--color-orange);
}
</style>
