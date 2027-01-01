<script setup lang="ts">
import { nextTick, ref, watch } from 'vue';

/** The step on screen: the next one comes from one side and the last leaves by the other. */
const props = defineProps<{ step: number }>();
const direction = ref<'forward' | 'back'>('forward');
const body = ref<HTMLElement | null>(null);

watch(
  () => props.step,
  async (now, before) => {
    direction.value = now > before ? 'forward' : 'back';
    await nextTick();
    // Still sliding in: focusing it must not scroll to where it is now.
    body.value?.querySelector<HTMLElement>(`[data-step="${now}"] [data-heading]`)?.focus({ preventScroll: true });
  },
  { flush: 'pre' },
);
</script>

<template>
  <div ref="body" class="relative min-h-0 flex-1 overflow-hidden">
    <Transition :name="direction">
      <div :key="step" :data-step="step" class="absolute inset-0 overflow-y-auto"><slot /></div>
    </Transition>
  </div>
</template>

<style scoped>
/* The global "reduce motion" rules turn these off. */
.forward-enter-active,
.forward-leave-active,
.back-enter-active,
.back-leave-active {
  transition:
    transform 0.32s cubic-bezier(0.22, 0.8, 0.26, 1),
    opacity 0.32s ease;
}
/* Only the one that comes can be used. */
.forward-leave-active,
.back-leave-active {
  pointer-events: none;
}
.forward-enter-from,
.back-leave-to {
  transform: translateX(calc(var(--way) * 100%));
  opacity: 0;
}
.forward-leave-to,
.back-enter-from {
  transform: translateX(calc(var(--way) * -35%));
  opacity: 0;
}
</style>
