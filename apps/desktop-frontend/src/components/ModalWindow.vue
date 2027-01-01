<script setup lang="ts">
import { XIcon } from '@orbiont/assets';
import { nextTick, onMounted, ref, useId } from 'vue';

import { useModal } from '../composables/modal';
import { t } from '../i18n';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

/** Window over the page. Look adapted from Orbiont's NewModal.vue. */
defineProps<{ title: string; large?: boolean; full?: boolean }>();
const emit = defineEmits<{ close: [] }>();
const id = useId();
const panel = ref<HTMLElement | null>(null);
const { isTop } = useModal(() => emit('close'));

onMounted(async () => {
  await nextTick();
  panel.value?.focus();
});
</script>

<template>
  <Teleport to="body">
    <div
      class="backdrop fixed inset-0 z-30 flex items-center justify-center p-6 max-md:p-0"
      :class="full ? 'md:!pt-14' : ''"
      :inert="!isTop"
      @pointerdown.self="emit('close')"
    >
      <div
        ref="panel"
        role="dialog"
        aria-modal="true"
        :aria-labelledby="id"
        tabindex="-1"
        class="panel-window flex max-h-full w-full flex-col overflow-hidden rounded-3xl max-md:rounded-none border border-solid border-surface-5 bg-surface-1 text-primary shadow-2xl focus:outline-none"
        :class="full ? 'h-full max-w-[96rem]' : large ? 'h-[44rem] max-w-5xl max-md:h-full' : 'max-w-2xl'"
      >
        <header class="flex items-center gap-3 border-0 border-b border-solid border-surface-5 bg-surface-3 py-4 ps-6 pe-4 max-md:py-3 max-md:ps-4">
          <slot name="icon" />
          <h2 :id="id" class="m-0 min-w-0 flex-1 break-words text-xl font-bold text-contrast">{{ title }}</h2>
          <Button icon-only :aria-label="t('common.close')" :title="t('common.close')" @click="emit('close')">
            <XIcon class="size-icon-sm" aria-hidden="true" />
          </Button>
        </header>
        <slot />
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.backdrop {
  background: rgb(0 0 0 / 0.6);
  margin-block: var(--safe-top) var(--safe-bottom);
  animation: appear 0.15s ease-out;
}
.panel-window {
  animation: pop 0.2s cubic-bezier(0.2, 0.9, 0.3, 1.1);
}
</style>
