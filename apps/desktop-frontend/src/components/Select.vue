<script setup lang="ts">
import { ChevronDownIcon } from '@orbiont/assets';
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';

import { t } from '../i18n';

export interface SelectOption {
  value: string;
  label: string;
  icon?: string;
}

const props = withDefaults(
  defineProps<{
    id?: string;
    modelValue: string;
    options: SelectOption[];
    disabled?: boolean;
    ariaLabel?: string;
  }>(),
  { disabled: false },
);

const emit = defineEmits<{ 'update:modelValue': [value: string] }>();

const open = ref(false);
const highlighted = ref(0);
const root = ref<HTMLElement | null>(null);
const button = ref<HTMLElement | null>(null);
const scrollBox = ref<HTMLElement | null>(null);
const needsScroll = ref(false);
const thumbTop = ref(0);
const thumbHeight = ref(100);
let draggingThumb = false;
let dragStartY = 0;
let dragStartScrollTop = 0;

const selected = computed(
  () => props.options.find((o) => o.value === props.modelValue) ?? props.options[0],
);

function indexOfSelected(): number {
  const index = props.options.findIndex((o) => o.value === props.modelValue);
  return index >= 0 ? index : 0;
}

function openMenu() {
  if (props.disabled) return;
  highlighted.value = indexOfSelected();
  open.value = true;
  void nextTick(updateThumb);
}

function updateThumb() {
  const el = scrollBox.value;
  if (!el) return;
  const maxScroll = el.scrollHeight - el.clientHeight;
  needsScroll.value = maxScroll > 1;
  if (!needsScroll.value) {
    thumbTop.value = 0;
    thumbHeight.value = 100;
    return;
  }
  thumbHeight.value = Math.max(12, (el.clientHeight / el.scrollHeight) * 100);
  thumbTop.value = (el.scrollTop / maxScroll) * (100 - thumbHeight.value);
}

function scrollByAmount(direction: 1 | -1) {
  scrollBox.value?.scrollBy({ top: direction * 120, behavior: 'smooth' });
}

function scrollHighlightedIntoView() {
  const el = scrollBox.value?.querySelector(`[data-index="${highlighted.value}"]`);
  el?.scrollIntoView({ block: 'nearest' });
}

function onThumbDown(event: PointerEvent) {
  const el = scrollBox.value;
  if (!el) return;
  draggingThumb = true;
  dragStartY = event.clientY;
  dragStartScrollTop = el.scrollTop;
  (event.target as HTMLElement).setPointerCapture(event.pointerId);
}

function onThumbMove(event: PointerEvent) {
  const el = scrollBox.value;
  if (!draggingThumb || !el) return;
  const maxScroll = el.scrollHeight - el.clientHeight;
  if (maxScroll <= 0 || el.clientHeight <= 0) return;
  el.scrollTop = dragStartScrollTop + ((event.clientY - dragStartY) / el.clientHeight) * maxScroll;
}

function onThumbUp() {
  draggingThumb = false;
}

function closeMenu() {
  open.value = false;
}

function choose(index: number) {
  const option = props.options[index];
  if (!option) return;
  emit('update:modelValue', option.value);
  closeMenu();
  button.value?.focus();
}

function onKeydown(event: KeyboardEvent) {
  if (props.disabled) return;
  const last = Math.max(props.options.length - 1, 0);
  switch (event.key) {
    case 'ArrowDown':
      event.preventDefault();
      if (!open.value) openMenu();
      else {
        highlighted.value = Math.min(highlighted.value + 1, last);
        scrollHighlightedIntoView();
      }
      break;
    case 'ArrowUp':
      event.preventDefault();
      if (!open.value) openMenu();
      else {
        highlighted.value = Math.max(highlighted.value - 1, 0);
        scrollHighlightedIntoView();
      }
      break;
    case 'Home':
      if (open.value) {
        event.preventDefault();
        highlighted.value = 0;
        scrollHighlightedIntoView();
      }
      break;
    case 'End':
      if (open.value) {
        event.preventDefault();
        highlighted.value = last;
        scrollHighlightedIntoView();
      }
      break;
    case 'Enter':
    case ' ':
      event.preventDefault();
      if (!open.value) openMenu();
      else choose(highlighted.value);
      break;
    case 'Escape':
      if (open.value) {
        event.preventDefault();
        closeMenu();
      }
      break;
    case 'Tab':
      closeMenu();
      break;
  }
}

function onOutside(event: PointerEvent) {
  if (root.value && !root.value.contains(event.target as Node)) closeMenu();
}

watch(
  () => props.modelValue,
  () => {
    highlighted.value = indexOfSelected();
  },
);

watch(
  () => props.options,
  () => {
    if (open.value) void nextTick(updateThumb);
  },
);

onMounted(() => {
  document.addEventListener('pointerdown', onOutside);
  window.addEventListener('resize', updateThumb);
});
onBeforeUnmount(() => {
  document.removeEventListener('pointerdown', onOutside);
  window.removeEventListener('resize', updateThumb);
});
</script>

<template>
  <div ref="root" class="relative" @keydown="onKeydown">
    <button
      :id="id"
      ref="button"
      type="button"
      class="field-button"
      :disabled="disabled"
      :aria-label="ariaLabel ?? selected?.label"
      :aria-expanded="open"
      aria-haspopup="listbox"
      @click.stop="open ? closeMenu() : openMenu()"
    >
      <img
        v-if="selected?.icon"
        :src="selected.icon"
        alt=""
        class="size-5 shrink-0 rounded-[4px] object-contain"
        aria-hidden="true"
      />
      <span class="min-w-0 flex-1 truncate text-left">{{ selected?.label ?? '' }}</span>
      <ChevronDownIcon
        class="size-5 shrink-0 text-secondary transition-transform"
        :class="open ? 'rotate-180' : ''"
        aria-hidden="true"
      />
    </button>
    <div
      v-if="open"
      class="absolute left-0 right-0 top-full z-30 mt-2 overflow-hidden rounded-xl border border-surface-5 bg-surface-3 shadow-2xl"
      role="listbox"
      :aria-label="ariaLabel"
    >
      <div
        ref="scrollBox"
        class="dropdown-scroll max-h-64 overflow-y-auto p-1 pr-5"
        @scroll="updateThumb"
      >
        <button
          v-for="(option, index) in options"
          :key="option.value"
          type="button"
          role="option"
          tabindex="-1"
          :data-index="index"
        :aria-selected="option.value === modelValue"
        class="flex w-full items-center gap-2 rounded-lg px-3 py-2 text-left font-medium text-primary hover:bg-surface-4"
        :class="[
          index === highlighted ? 'bg-surface-4' : '',
          option.value === modelValue ? 'font-semibold text-contrast' : '',
        ]"
        @click.stop="choose(index)"
        @mouseenter="highlighted = index"
      >
        <img
          v-if="option.icon"
          :src="option.icon"
          alt=""
          class="size-5 shrink-0 rounded-[4px] object-contain"
          aria-hidden="true"
        />
        <span class="min-w-0 flex-1 truncate">{{ option.label }}</span>
        <svg
          v-if="option.value === modelValue"
          class="size-[18px] shrink-0 text-brand"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="3"
          stroke-linecap="round"
          stroke-linejoin="round"
          aria-hidden="true"
        >
          <path d="M4 12.5l5 5L20 6.5" />
        </svg>
        </button>
      </div>
      <div
        v-if="needsScroll"
        class="pointer-events-none absolute bottom-1 right-1 top-1 flex w-3 flex-col items-center"
      >
        <button
          type="button"
          class="scroll-arrow"
          :aria-label="t('common.scrollUp')"
          @click.stop="scrollByAmount(-1)"
        >
          <svg
            class="size-[11px]"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="2.5"
            stroke-linecap="round"
            stroke-linejoin="round"
            aria-hidden="true"
          >
            <path d="M6 14l6-6 6 6" />
          </svg>
        </button>
        <div class="relative w-full flex-1">
          <div
            class="scroll-thumb"
            :style="{ top: `${thumbTop}%`, height: `${thumbHeight}%` }"
            @pointerdown.stop="onThumbDown"
            @pointermove="onThumbMove"
            @pointerup="onThumbUp"
            @pointercancel="onThumbUp"
          ></div>
        </div>
        <button
          type="button"
          class="scroll-arrow"
          :aria-label="t('common.scrollDown')"
          @click.stop="scrollByAmount(1)"
        >
          <svg
            class="size-[11px]"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="2.5"
            stroke-linecap="round"
            stroke-linejoin="round"
            aria-hidden="true"
          >
            <path d="M6 10l6 6 6-6" />
          </svg>
        </button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.field-button {
  display: flex;
  width: 100%;
  height: 2.5rem;
  align-items: center;
  gap: 0.5rem;
  border-radius: 0.875rem;
  border: 1px solid var(--surface-5);
  background: var(--surface-4);
  color: var(--color-text-default);
  font: inherit;
  font-weight: 500;
  padding: 0 0.75rem 0 1rem;
  cursor: pointer;
}
.field-button:hover:not(:disabled) {
  color: var(--color-text-primary);
}
.field-button:focus-visible {
  outline: none;
  color: var(--color-text-primary);
  box-shadow: 0 0 0 4px var(--brand-shadow);
}
.field-button:disabled {
  cursor: not-allowed;
  opacity: 0.5;
}
/* Native scrollbar hidden: the overlay bar (arrows + thin thumb) replaces it. */
.dropdown-scroll {
  scrollbar-width: none;
}
.dropdown-scroll::-webkit-scrollbar {
  display: none;
}
.scroll-arrow {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 100%;
  height: 12px;
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--color-text-tertiary);
  cursor: pointer;
  pointer-events: auto;
  flex-shrink: 0;
}
.scroll-arrow:hover {
  color: var(--color-text-primary);
}
.scroll-thumb {
  position: absolute;
  left: 50%;
  transform: translateX(-50%);
  width: 3px;
  min-height: 24px;
  border-radius: 999px;
  background: color-mix(in srgb, var(--color-text-primary) 22%, transparent);
  cursor: pointer;
  pointer-events: auto;
  touch-action: none;
}
.scroll-thumb:hover {
  background: color-mix(in srgb, var(--color-text-primary) 38%, transparent);
}
</style>
