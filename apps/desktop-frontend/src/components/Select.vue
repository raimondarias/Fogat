<script setup lang="ts">
import { CheckIcon, ChevronDownIcon } from '@orbiont/assets';
import { computed, nextTick, ref, useId, watch } from 'vue';

import { usePopup } from '../composables/popup';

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
    /** Said before the option, inside the button: "Sort by: Newest". */
    prefix?: string;
  }>(),
  { disabled: false },
);

// Look adapted from Orbiont's Combobox.vue.
const emit = defineEmits<{ 'update:modelValue': [value: string] }>();

const listId = useId();
const highlighted = ref(0);
const button = ref<HTMLElement | null>(null);
const scrollBox = ref<HTMLElement | null>(null);
const { open, style } = usePopup(button, scrollBox, { matchWidth: true });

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
  // Once to draw the list and once more to give it its height.
  void nextTick().then(() => nextTick(scrollHighlightedIntoView));
}

function scrollHighlightedIntoView() {
  const el = scrollBox.value?.querySelector(`[data-index="${highlighted.value}"]`);
  el?.scrollIntoView({ block: 'nearest' });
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

/** Typing goes to the option that starts like that: "1.20" in a list of versions. */
let typed = '';
let typedAt = 0;
function search(key: string) {
  const now = Date.now();
  typed = (now - typedAt > 800 ? '' : typed) + key.toLowerCase();
  typedAt = now;
  const index = props.options.findIndex((o) => o.label.toLowerCase().startsWith(typed));
  if (index < 0) return;
  if (!open.value) openMenu();
  highlighted.value = index;
  void nextTick(scrollHighlightedIntoView);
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
    default:
      if (event.key.length === 1 && !event.metaKey && !event.ctrlKey) search(event.key);
  }
}

watch(
  () => props.modelValue,
  () => {
    highlighted.value = indexOfSelected();
  },
);
</script>

<template>
  <div class="relative" @keydown="onKeydown">
    <button
      :id="id"
      ref="button"
      type="button"
      class="field-button"
      :disabled="disabled"
      role="combobox"
      :aria-label="ariaLabel"
      :aria-expanded="open"
      :aria-controls="open ? listId : undefined"
      :aria-activedescendant="open ? `${listId}-${highlighted}` : undefined"
      aria-haspopup="listbox"
      @click.stop="open ? closeMenu() : openMenu()"
    >
      <img
        v-if="selected?.icon"
        :src="selected.icon"
        alt=""
        class="size-5 shrink-0 rounded-[4px] object-contain"
      />
      <span class="min-w-0 flex-1 truncate text-left">
        <span v-if="prefix" class="font-medium text-secondary">{{ prefix }}: </span>{{ selected?.label ?? '' }}
      </span>
      <ChevronDownIcon
        class="size-icon-sm shrink-0 text-secondary transition-transform duration-150"
        :class="open ? 'rotate-180' : ''"
        aria-hidden="true"
      />
    </button>
    <Teleport to="body">
      <Transition name="unfold">
        <div
          v-if="open"
          :id="listId"
          ref="scrollBox"
          class="fixed z-50 overflow-y-auto rounded-[14px] border border-solid border-surface-5 bg-surface-4 text-primary shadow-2xl"
          :style="style"
          role="listbox"
          :aria-label="ariaLabel ?? selected?.label"
          @mousedown.prevent
        >
          <div
            v-for="(option, index) in options"
            :id="`${listId}-${index}`"
            :key="option.value"
            role="option"
            :data-index="index"
            :aria-selected="option.value === modelValue"
            class="flex cursor-pointer items-center gap-2.5 px-3 py-2.5 font-semibold leading-tight"
            :class="[
              option.value === modelValue ? 'bg-brand-highlight text-contrast' : '',
              index === highlighted ? 'option-current' : '',
            ]"
            @click.stop="choose(index)"
            @mousemove="highlighted = index"
          >
            <img v-if="option.icon" :src="option.icon" alt="" class="size-5 shrink-0 rounded-[4px] object-contain" />
            <span class="min-w-0 flex-1 truncate">{{ option.label }}</span>
            <CheckIcon v-if="option.value === modelValue" class="size-icon-sm shrink-0" aria-hidden="true" />
          </div>
        </div>
      </Transition>
    </Teleport>
  </div>
</template>

<style scoped>
.field-button {
  display: flex;
  width: 100%;
  height: 2.25rem;
  align-items: center;
  gap: 0.5rem;
  border-radius: 0.75rem;
  font-size: 1rem;
  border: 1px solid var(--surface-5);
  background: var(--surface-4);
  color: var(--color-text-default);
  font: inherit;
  font-weight: 510;
  padding: 0 0.625rem 0 0.75rem;
  cursor: pointer;
  transition:
    border-color 0.15s,
    box-shadow 0.15s;
}
.field-button:hover:not(:disabled) {
  border-color: var(--color-text-tertiary);
  color: var(--color-text-primary);
}
.field-button:focus-visible,
.field-button[aria-expanded='true']:not(:disabled) {
  outline: none;
  border-color: var(--color-brand);
  color: var(--color-text-primary);
  box-shadow: 0 0 0 3px var(--brand-shadow);
}
.field-button:disabled {
  cursor: not-allowed;
  opacity: 0.5;
}
.option-current:not([aria-selected='true']) {
  background: var(--surface-5);
  color: var(--color-text-primary);
}
</style>
