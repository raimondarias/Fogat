<script setup lang="ts">
import { ChevronDownIcon } from '@orbiont/assets';
import { ref, useId } from 'vue';

/** Collapsible group of filters. Look adapted from Orbiont's SearchSidebarFilter.vue. */
defineProps<{ title: string; count?: number }>();
const open = ref(true);
const id = useId();
</script>

<template>
  <section class="border-0 border-b border-solid border-surface-5 py-3 last:border-b-0">
    <h3 class="m-0">
      <button type="button" class="group-title" :aria-expanded="open" :aria-controls="id" @click="open = !open">
        <span class="flex-1">{{ title }}</span>
        <span v-if="count" class="rounded-full bg-brand px-2 text-xs font-bold leading-5 text-[--color-accent-contrast]">{{ count }}</span>
        <ChevronDownIcon class="size-icon-sm text-secondary transition-transform" :class="open ? 'rotate-180' : ''" aria-hidden="true" />
      </button>
    </h3>
    <div v-show="open" :id="id" class="mt-2"><slot /></div>
  </section>
</template>

<style scoped>
.group-title {
  display: flex;
  width: 100%;
  align-items: center;
  gap: 0.5rem;
  border: 0;
  border-radius: 0.5rem;
  background: transparent;
  padding: 0.125rem 0;
  color: var(--color-text-primary);
  font: inherit;
  font-size: 1rem;
  font-weight: 590;
  text-align: left;
  cursor: pointer;
}
.group-title:focus-visible {
  outline: none;
  box-shadow: 0 0 0 4px var(--brand-shadow);
}
</style>
