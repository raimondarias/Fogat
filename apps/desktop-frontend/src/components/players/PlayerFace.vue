<script setup lang="ts">
import { useSkin } from '../../composables/skins';

/** The face of their skin; a letter while it loads or if there is none. */
const props = withDefaults(defineProps<{ name: string; uuid?: string | null; size?: number; online?: boolean }>(), {
  uuid: null,
  size: 36,
});
const skin = useSkin(() => ({ name: props.name, uuid: props.uuid }));
</script>

<template>
  <span class="face" :style="{ width: `${size}px`, height: `${size}px` }" aria-hidden="true">
    <img v-if="skin" :src="skin.face" alt="" />
    <template v-else>{{ name.replace(/^\./, '')[0] }}</template>
    <span v-if="online" class="dot" />
  </span>
</template>

<style scoped>
.face {
  position: relative;
  display: flex;
  flex-shrink: 0;
  align-items: center;
  justify-content: center;
  border-radius: 0.375rem;
  background: var(--surface-5);
  color: var(--color-text-primary);
  font-weight: 590;
  text-transform: uppercase;
}
.face img {
  width: 100%;
  height: 100%;
  border-radius: inherit;
  image-rendering: pixelated;
}
.dot {
  position: absolute;
  inset-inline-end: -0.2rem;
  bottom: -0.2rem;
  width: 0.7rem;
  height: 0.7rem;
  border: 2px solid var(--surface-2);
  border-radius: 999px;
  background: var(--color-green);
}
</style>
