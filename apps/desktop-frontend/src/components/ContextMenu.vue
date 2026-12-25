<script setup lang="ts">
import { nextTick, ref, shallowRef, watch } from 'vue';

import type { MenuItem } from './MenuButton.vue';
import { useMenuKeys } from '../composables/menu';
import { usePopup, type PopupAnchor } from '../composables/popup';

export type ContextItem = MenuItem & { shortcut?: string };

/** The actions of a right click, at a place in the window. Groups are separated by a line. */
const props = defineProps<{ label: string; at: { x: number; y: number } | null; groups: ContextItem[][] }>();
/** `dismissed` when it was not closed from inside: the focus may already be elsewhere. */
const emit = defineEmits<{ close: [dismissed: boolean] }>();

const anchor = shallowRef<PopupAnchor | null>(null);
const panel = ref<HTMLElement | null>(null);
const { open, style } = usePopup(anchor, panel, { gap: 0, maxHeight: 480, onDismiss: () => emit('close', true) });
const { focusFirst, onKeydown } = useMenuKeys(panel, () => emit('close', false));

watch(
  () => props.at,
  async (at) => {
    // Closed first: a second right click has to place it again.
    open.value = false;
    if (!at) return;
    await nextTick();
    anchor.value = { getBoundingClientRect: () => new DOMRect(at.x, at.y), contains: () => false };
    open.value = true;
    await nextTick();
    focusFirst();
  },
);

function choose(item: ContextItem) {
  emit('close', false);
  item.action();
}
</script>

<template>
  <Teleport to="body">
    <Transition name="unfold">
      <div
        v-if="open"
        ref="panel"
        role="menu"
        :aria-label="label"
        class="fixed z-50 min-w-56 overflow-y-auto rounded-[14px] border border-solid border-surface-5 bg-surface-4 p-1.5 text-primary shadow-2xl"
        :style="style"
        @keydown="onKeydown"
        @contextmenu.prevent
      >
        <template v-for="(group, index) in groups" :key="index">
          <div v-if="index" role="separator" class="mx-2 my-1 h-px bg-surface-5" />
          <button
            v-for="item in group"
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
            <span v-if="item.shortcut" class="ml-auto pl-4 text-sm text-primary" aria-hidden="true">{{ item.shortcut }}</span>
          </button>
        </template>
      </div>
    </Transition>
  </Teleport>
</template>
