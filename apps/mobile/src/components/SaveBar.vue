<script setup lang="ts">
import { LoaderCircle } from 'lucide-vue-next';
import { onUnmounted, watchEffect } from 'vue';

import { t } from '../i18n';
import { unsaved } from '../route';

/** Takes the place of the floating menu while there is something to save. */
const props = defineProps<{ shown: boolean; saving: boolean; disabled?: boolean }>();
defineEmits<{ save: []; undo: [] }>();
watchEffect(() => (unsaved.value = props.shown));
onUnmounted(() => (unsaved.value = false));
</script>

<template>
  <Teleport to="body">
    <Transition name="bar">
      <div v-if="shown" class="save" role="region" :aria-label="t('save.pending')">
        <button type="button" class="button grow" :disabled="saving" @click="$emit('undo')">{{ t('save.undo') }}</button>
        <button type="button" class="button main grow" :disabled="saving || disabled" @click="$emit('save')">
          <LoaderCircle v-if="saving" class="spin" :size="20" aria-hidden="true" />{{ t('save.save') }}
        </button>
      </div>
    </Transition>
  </Teleport>
</template>

<style scoped>
.save {
  position: fixed;
  z-index: 6;
  left: 50%;
  bottom: calc(0.75rem + env(safe-area-inset-bottom));
  display: flex;
  gap: 0.5rem;
  width: min(27rem, calc(100% - 2rem));
  padding: 0.5rem;
  border: 1px solid var(--line);
  border-radius: 1.5rem;
  background: var(--card);
  box-shadow: var(--shade);
  transform: translateX(-50%);
}
.bar-enter-active {
  transition: transform 0.45s var(--spring), opacity 0.2s;
}
.bar-leave-active {
  transition: transform 0.22s ease-in, opacity 0.2s;
}
.bar-enter-from,
.bar-leave-to {
  opacity: 0;
  transform: translate(-50%, calc(100% + 2rem));
}
</style>
