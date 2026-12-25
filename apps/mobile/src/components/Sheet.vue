<script setup lang="ts">
import { onMounted, ref } from 'vue';

/** A panel from the bottom, within reach of the thumb. */
defineProps<{ title: string }>();
const emit = defineEmits<{ close: [] }>();
const dialog = ref<HTMLDialogElement>();
onMounted(() => dialog.value?.showModal());
</script>

<template>
  <dialog ref="dialog" :aria-label="title" @cancel.prevent="emit('close')" @click.self="emit('close')">
    <div class="body">
      <h2 class="title">{{ title }}</h2>
      <slot />
    </div>
  </dialog>
</template>

<style scoped>
dialog {
  width: 100%;
  max-width: 40rem;
  max-height: 88dvh;
  margin: auto auto 0;
  padding: 0;
  border: 0;
  border-radius: 1.25rem 1.25rem 0 0;
  background: var(--card);
  color: var(--text);
  overflow-y: auto;
  overscroll-behavior: contain;
  animation: rise 0.22s cubic-bezier(0.2, 0.9, 0.3, 1);
}
dialog::backdrop {
  background: rgb(0 0 0 / 0.55);
}
.body {
  display: flex;
  flex-direction: column;
  gap: 1rem;
  padding: 1.25rem 1.25rem calc(1.25rem + env(safe-area-inset-bottom));
}
.title {
  overflow-wrap: anywhere;
}
@keyframes rise {
  from {
    transform: translateY(40%);
    opacity: 0;
  }
}
</style>
