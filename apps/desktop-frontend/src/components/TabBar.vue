<script setup lang="ts" generic="T extends string">
import { nextTick, ref } from 'vue';

/** Accessible tabs: arrow keys, Home and End move between them. */
const props = defineProps<{
  modelValue: T;
  tabs: { value: T; label: string; count?: number }[];
  label: string;
  /** Smaller, boxed look for tabs inside a page section. */
  compact?: boolean;
}>();
const emit = defineEmits<{ 'update:modelValue': [value: T] }>();
const list = ref<HTMLElement | null>(null);

async function onKeydown(event: KeyboardEvent) {
  const index = props.tabs.findIndex((tab) => tab.value === props.modelValue);
  const last = props.tabs.length - 1;
  const next = {
    ArrowRight: index === last ? 0 : index + 1,
    ArrowLeft: index === 0 ? last : index - 1,
    Home: 0,
    End: last,
  }[event.key];
  const target = next === undefined ? undefined : props.tabs[next];
  if (!target) return;
  event.preventDefault();
  emit('update:modelValue', target.value);
  await nextTick();
  list.value?.querySelector<HTMLElement>('[aria-selected="true"]')?.focus();
}
</script>

<template>
  <div
    ref="list"
    role="tablist"
    :aria-label="label"
    :class="
      compact
        ? 'inline-flex max-w-full flex-wrap gap-1 rounded-xl bg-surface-3 p-1'
        : 'flex flex-wrap gap-x-5 border-0 border-b border-solid border-surface-5'
    "
    @keydown="onKeydown"
  >
    <button
      v-for="tab in tabs"
      :key="tab.value"
      type="button"
      role="tab"
      :aria-selected="tab.value === modelValue"
      :tabindex="tab.value === modelValue ? 0 : -1"
      class="cursor-pointer whitespace-nowrap border-0 font-semibold focus-visible:outline-none focus-visible:ring-4 focus-visible:ring-inset focus-visible:ring-brand-shadow"
      :class="[
        compact ? 'rounded-lg px-3 py-1.5 text-sm' : 'tab-line rounded-t-md px-0.5 pb-3 pt-1 text-base',
        tab.value === modelValue
          ? compact
            ? 'bg-surface-5 text-contrast'
            : 'tab-line-active bg-transparent text-contrast'
          : 'bg-transparent text-secondary hover:text-contrast',
      ]"
      @click="emit('update:modelValue', tab.value)"
    >
      {{ tab.label }}
      <span v-if="tab.count" class="ml-1 font-medium text-secondary">{{ tab.count }}</span>
    </button>
  </div>
</template>

<style scoped>
.tab-line-active {
  box-shadow: inset 0 -2px 0 var(--color-brand);
}
</style>
