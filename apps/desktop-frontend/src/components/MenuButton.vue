<script setup lang="ts">
import type { Component } from 'vue';

import { useMenu } from '../composables/menu';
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

const { root, panel, open, style, toggle, close, onKeydown } = useMenu({ alignEnd: true });

function choose(item: MenuItem) {
  close();
  item.action();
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
          <component :is="item.icon" class="size-icon-sm shrink-0" aria-hidden="true" /> {{ item.label }}
        </button>
      </div>
    </Transition>
  </Teleport>
</template>
