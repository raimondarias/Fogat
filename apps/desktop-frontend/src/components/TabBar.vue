<script setup lang="ts" generic="T extends string">
import { nextTick, onBeforeUnmount, onMounted, ref, watch, type Component } from 'vue';

import { rtl } from '../i18n';

/** Look adapted from Orbiont's NavTabs.vue. Accessible: arrow keys, Home and End move between them. */
const props = defineProps<{
  modelValue: T;
  tabs: { value: T; label: string; count?: number; icon?: Component }[];
  label: string;
  compact?: boolean;
}>();
const emit = defineEmits<{ 'update:modelValue': [value: T] }>();
const list = ref<HTMLElement | null>(null);

/** The color slides from one tab to the next. */
const slider = ref<Record<string, string> | null>(null);
const moves = ref(false);
function place() {
  const tab = list.value?.querySelector<HTMLElement>('[aria-selected="true"]');
  if (!tab) return;
  slider.value = {
    transform: `translate(${tab.offsetLeft}px, ${tab.offsetTop}px)`,
    width: `${tab.offsetWidth}px`,
    height: `${tab.offsetHeight}px`,
  };
}
const observer = new ResizeObserver(place);
onMounted(async () => {
  place();
  if (list.value) observer.observe(list.value);
  await nextTick();
  requestAnimationFrame(() => (moves.value = true));
});
onBeforeUnmount(() => observer.disconnect());
watch(() => [props.modelValue, props.tabs], place, { flush: 'post' });
// The value may change later than the key press, as when it follows the address.
watch(
  () => props.modelValue,
  () => {
    if (list.value?.contains(document.activeElement)) {
      list.value.querySelector<HTMLElement>('[aria-selected="true"]')?.focus();
    }
  },
  { flush: 'post' },
);

async function onKeydown(event: KeyboardEvent) {
  const index = props.tabs.findIndex((tab) => tab.value === props.modelValue);
  const last = props.tabs.length - 1;
  const [back, ahead] = [index === 0 ? last : index - 1, index === last ? 0 : index + 1];
  const next = {
    ArrowRight: rtl.value ? back : ahead,
    ArrowLeft: rtl.value ? ahead : back,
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
    class="relative isolate inline-flex max-w-full flex-wrap gap-0.5 self-start rounded-[1.5rem] border border-solid border-surface-5 bg-surface-3"
    :class="compact ? 'p-0.5 is-compact' : 'p-1'"
    @keydown="onKeydown"
  >
    <span v-if="slider" class="slider" :class="moves ? 'slider-moves' : ''" :style="slider" aria-hidden="true" />
    <button
      v-for="tab in tabs"
      :key="tab.value"
      type="button"
      role="tab"
      :aria-selected="tab.value === modelValue"
      :tabindex="tab.value === modelValue ? 0 : -1"
      class="tab"
      @click="emit('update:modelValue', tab.value)"
    >
      <component :is="tab.icon" v-if="tab.icon" class="size-icon-sm shrink-0" aria-hidden="true" />
      {{ tab.label }}
      <span v-if="tab.count" class="-ms-1 font-medium opacity-70">{{ tab.count }}</span>
    </button>
  </div>
</template>

<style scoped>
.tab {
  display: inline-flex;
  align-items: center;
  gap: 0.5rem;
  border: 0;
  border-radius: 999px;
  background: transparent;
  padding: 0.5rem 1rem;
  white-space: nowrap;
  color: var(--color-text-primary);
  font: inherit;
  font-size: 0.9375rem;
  font-weight: 590;
  line-height: 1.25rem;
  cursor: pointer;
  transition:
    background-color 0.15s,
    transform 0.1s;
}
.is-compact .tab {
  padding: 0.25rem 0.75rem;
  font-size: 0.8125rem;
}
.tab:hover {
  background: var(--surface-4);
}
.tab:active {
  transform: scale(0.97);
}
.tab[aria-selected='true'] {
  background: transparent;
}
.slider {
  position: absolute;
  top: 0;
  left: 0;
  z-index: -1;
  border-radius: 999px;
  background: var(--selected-bg);
}
.slider-moves {
  transition:
    transform 0.2s ease-in-out,
    width 0.2s ease-in-out;
}
</style>
