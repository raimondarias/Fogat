<script setup lang="ts">
import { ChevronLeftIcon, ChevronRightIcon } from '@orbiont/assets';
import { computed } from 'vue';

import { t } from '../i18n';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

/** First, last and the ones around the current page. Look adapted from Orbiont's Pagination.vue. */
const props = defineProps<{ count: number; label: string }>();
const page = defineModel<number>({ required: true });

const items = computed<(number | 'gap')[]>(() => {
  const near = [page.value - 1, page.value, page.value + 1];
  const numbers = [...new Set([1, ...near, props.count])].filter((n) => n >= 1 && n <= props.count);
  return numbers.flatMap((n, i) => {
    const before = numbers[i - 1];
    if (before === undefined || n - before === 1) return [n];
    // A gap of one page is that page.
    return n - before === 2 ? [n - 1, n] : ['gap' as const, n];
  });
});
</script>

<template>
  <nav v-if="count > 1" class="flex items-center gap-1" :aria-label="label">
    <Button icon-only :disabled="page <= 1" :aria-label="t('browse.previous')" :title="t('browse.previous')" @click="page--">
      <ChevronLeftIcon class="flip size-icon-sm" aria-hidden="true" />
    </Button>
    <template v-for="(item, index) in items" :key="index">
      <span v-if="item === 'gap'" class="px-1 text-secondary" aria-hidden="true">…</span>
      <button
        v-else
        type="button"
        class="page-button"
        :aria-label="t('browse.page', { page: item })"
        :aria-current="item === page ? 'page' : undefined"
        @click="page = item"
      >
        {{ item }}
      </button>
    </template>
    <Button icon-only :disabled="page >= count" :aria-label="t('browse.next')" :title="t('browse.next')" @click="page++">
      <ChevronRightIcon class="flip size-icon-sm" aria-hidden="true" />
    </Button>
  </nav>
</template>

<style scoped>
.page-button {
  display: inline-flex;
  min-width: 2.25rem;
  height: 2.25rem;
  align-items: center;
  justify-content: center;
  border: 0;
  border-radius: 0.75rem;
  background: transparent;
  padding: 0 0.5rem;
  color: var(--color-text-default);
  font: inherit;
  font-weight: 510;
  font-variant-numeric: tabular-nums;
  cursor: pointer;
}
.page-button:hover:not(:disabled) {
  background: var(--surface-4);
}
.page-button[aria-current] {
  background: var(--selected-bg);
  color: var(--color-text-primary);
}
.page-button:disabled {
  cursor: not-allowed;
  opacity: 0.4;
}
</style>
