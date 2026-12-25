<script setup lang="ts">
/**
 * Card that floats over the bottom of the page.
 * Look and motion adapted from Orbiont's FloatingActionBar.vue.
 */
defineProps<{ shown: boolean; label: string }>();
</script>

<template>
  <div class="pointer-events-none sticky bottom-4 z-20 mt-auto" aria-live="polite">
    <Transition name="bar">
      <div v-if="shown" class="pt-5">
        <div
          role="toolbar"
          :aria-label="label"
          class="pointer-events-auto flex flex-wrap items-center gap-2 rounded-[20px] border border-solid border-surface-5 bg-surface-3 py-2.5 pl-5 pr-3 shadow-[0_1px_3px_rgba(0,0,0,0.3),0_10px_28px_rgba(0,0,0,0.3)]"
        >
          <slot />
        </div>
      </div>
    </Transition>
  </div>
</template>
