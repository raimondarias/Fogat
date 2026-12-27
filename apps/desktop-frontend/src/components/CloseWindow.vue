<script setup lang="ts">
import { PlayIcon, StopCircleIcon } from '@orbiont/assets';
import { nextTick, onMounted, ref } from 'vue';

import { closeApp } from '../api';
import { run } from '../composables/servers';
import { rememberedClose } from '../composables/settingsWindow';
import { t } from '../i18n';
import ModalWindow from './ModalWindow.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

/** The window was closed with servers on: they stay, or they stop and Fogat quits. */
const emit = defineEmits<{ close: [] }>();

const remember = ref(false);
const working = ref(false);
const first = ref<HTMLButtonElement | null>(null);

// After the window has taken the focus itself.
onMounted(async () => {
  await nextTick();
  first.value?.focus();
});

async function choose(choice: 'background' | 'stop') {
  if (working.value) return;
  working.value = true;
  const always = remember.value;
  if (await run(() => closeApp(choice, always))) {
    if (always) rememberedClose.value = choice;
    emit('close');
  }
  working.value = false;
}
</script>

<template>
  <ModalWindow :title="t('close.title')" @close="working || emit('close')">
    <div class="flex min-h-0 flex-col gap-4 overflow-y-auto p-6">
      <p class="m-0 leading-relaxed text-secondary">{{ t('close.text') }}</p>
      <div class="flex flex-col gap-2">
        <button ref="first" type="button" class="choice choice-primary" :aria-disabled="working" @click="choose('background')">
          <PlayIcon class="mt-0.5 size-icon shrink-0 text-brand" aria-hidden="true" />
          <span class="min-w-0">
            <span class="block font-semibold text-contrast">{{ t('close.keep') }}</span>
            <span class="mt-0.5 block text-sm leading-relaxed text-secondary">{{ t('close.keepText') }}</span>
          </span>
        </button>
        <button type="button" class="choice" :aria-disabled="working" @click="choose('stop')">
          <StopCircleIcon class="mt-0.5 size-icon shrink-0 text-secondary" aria-hidden="true" />
          <span class="min-w-0">
            <span class="block font-semibold text-contrast">{{ t('close.stop') }}</span>
            <span class="mt-0.5 block text-sm leading-relaxed text-secondary">{{ t('close.stopText') }}</span>
          </span>
        </button>
      </div>
      <div class="flex flex-wrap items-center gap-x-4 gap-y-3">
        <label class="flex min-w-60 flex-1 cursor-pointer items-start gap-3">
          <input v-model="remember" type="checkbox" class="check mt-[3px]" />
          <span>
            {{ t('close.always') }}
            <span class="block text-sm text-secondary">{{ t('close.alwaysHint') }}</span>
          </span>
        </label>
        <Button class="ms-auto" :disabled="working" @click="emit('close')">{{ t('common.cancel') }}</Button>
      </div>
    </div>
  </ModalWindow>
</template>

<style scoped>
.choice {
  display: flex;
  width: 100%;
  align-items: flex-start;
  gap: 0.875rem;
  border: 1px solid var(--surface-5);
  border-radius: 0.875rem;
  background: var(--surface-3);
  padding: 0.875rem 1rem;
  color: var(--color-text-default);
  font: inherit;
  text-align: start;
  cursor: pointer;
  transition:
    border-color 0.15s,
    background-color 0.15s;
}
.choice:hover {
  border-color: var(--color-text-tertiary);
}
.choice-primary,
.choice-primary:hover {
  border-color: var(--color-brand);
  background: var(--color-brand-highlight);
}
.choice:focus-visible {
  outline: 2px solid var(--color-brand);
  outline-offset: 2px;
}
.choice[aria-disabled='true'] {
  cursor: default;
  opacity: 0.6;
}
</style>
