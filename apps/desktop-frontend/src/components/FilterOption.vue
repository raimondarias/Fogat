<script setup lang="ts">
import { CheckIcon } from '@orbiont/assets';
import type { Component } from 'vue';

defineProps<{ label: string; icon?: Component; selected: boolean }>();
defineEmits<{ toggle: [] }>();
</script>

<template>
  <button type="button" class="filter-option" :aria-pressed="selected" @click="$emit('toggle')">
    <component :is="icon" v-if="icon" class="size-icon-sm shrink-0" aria-hidden="true" />
    <span class="min-w-0 flex-1">{{ label }}</span>
    <CheckIcon v-if="selected" class="size-icon-sm shrink-0" aria-hidden="true" />
  </button>
</template>

<style scoped>
.filter-option {
  display: flex;
  width: 100%;
  align-items: center;
  gap: 0.5rem;
  border: 0;
  border-radius: 0.625rem;
  background: transparent;
  padding: 0.375rem 0.5rem;
  color: var(--color-text-tertiary);
  font: inherit;
  font-size: 0.9375rem;
  font-weight: 510;
  text-align: left;
  cursor: pointer;
}
.filter-option:hover {
  background: var(--surface-4);
  color: var(--color-text-primary);
}
.filter-option[aria-pressed='true'] {
  background: var(--selected-bg);
  color: var(--color-text-primary);
}
.filter-option:focus-visible {
  outline: none;
  box-shadow: 0 0 0 4px var(--brand-shadow);
}
</style>
