<script setup lang="ts">
import type { Component } from 'vue';
import { nextTick, ref } from 'vue';

import { usePopup } from '../composables/popup';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

export interface MenuItem {
  label: string;
  icon: Component;
  action: () => unknown;
  danger?: boolean;
  disabled?: boolean;
}

/** Button that opens a list of actions. Look adapted from Orbiont's menus. */
const props = defineProps<{ label: string; items: MenuItem[]; quiet?: boolean; disabled?: boolean }>();

const root = ref<HTMLElement | null>(null);
const panel = ref<HTMLElement | null>(null);
const { open, style } = usePopup(root, panel, { alignEnd: true });

const buttons = () => [...(panel.value?.querySelectorAll<HTMLElement>('button:not(:disabled)') ?? [])];
const focusTrigger = () => root.value?.querySelector('button')?.focus();

async function toggle() {
  open.value = !open.value;
  if (!open.value) return;
  await nextTick();
  buttons()[0]?.focus({ preventScroll: true });
}

function choose(item: MenuItem) {
  open.value = false;
  focusTrigger();
  item.action();
}

function onKeydown(event: KeyboardEvent) {
  const list = buttons();
  const at = list.indexOf(document.activeElement as HTMLElement);
  const to = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: -1 }[event.key];
  if (to !== undefined) {
    event.preventDefault();
    list.at(to % list.length)?.focus();
  } else if (event.key === 'Escape' || event.key === 'Tab') {
    event.preventDefault();
    event.stopPropagation();
    open.value = false;
    focusTrigger();
  }
}
</script>

<template>
  <span ref="root" class="inline-flex">
    <button
      v-if="props.quiet"
      type="button"
      class="icon-button !size-8 disabled:opacity-40"
      :aria-label="label"
      :title="label"
      aria-haspopup="menu"
      :aria-expanded="open"
      :disabled="disabled"
      @click.stop="toggle"
    >
      <slot />
    </button>
    <Button v-else aria-haspopup="menu" :aria-expanded="open" :disabled="disabled" @click.stop="toggle"><slot /></Button>
  </span>
  <Teleport to="body">
    <Transition name="unfold">
      <div
        v-if="open"
        ref="panel"
        role="menu"
        :aria-label="label"
        class="fixed z-50 min-w-48 overflow-y-auto rounded-[14px] border border-solid border-surface-5 bg-surface-4 p-1.5 text-primary shadow-2xl"
        :style="style"
        @keydown="onKeydown"
      >
        <button
          v-for="item in items"
          :key="item.label"
          type="button"
          role="menuitem"
          tabindex="-1"
          class="menu-item"
          :class="item.danger ? 'text-red' : 'text-primary'"
          :disabled="item.disabled"
          @click="choose(item)"
        >
          <component :is="item.icon" class="size-5 shrink-0" aria-hidden="true" /> {{ item.label }}
        </button>
      </div>
    </Transition>
  </Teleport>
</template>

<style scoped>
.menu-item {
  display: flex;
  width: 100%;
  align-items: center;
  gap: 0.625rem;
  border: 0;
  border-radius: 0.625rem;
  background: transparent;
  padding: 0.5rem 0.75rem;
  font: inherit;
  font-weight: 600;
  text-align: left;
  white-space: nowrap;
  cursor: pointer;
}
.menu-item:hover:not(:disabled),
.menu-item:focus {
  outline: none;
  background: var(--surface-5);
}
.menu-item:focus-visible {
  box-shadow: inset 0 0 0 2px var(--color-brand);
}
.menu-item:disabled {
  cursor: not-allowed;
  opacity: 0.45;
}
</style>
