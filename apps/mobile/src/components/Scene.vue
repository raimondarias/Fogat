<script setup lang="ts">
import { onMounted, onUnmounted, ref, watch } from 'vue';

import { drawScene, SCENE_HEIGHT, SCENE_WIDTH, type Scene } from '../../../desktop-frontend/src/pixelScenes';
import { calm } from '../motion';

/** Fogat's own pixel landscapes, one per kind of server. They move if it is on, and lose their colour if it is not. */
const props = defineProps<{ of: string; alive?: boolean; lit?: boolean }>();
const canvas = ref<HTMLCanvasElement>();
let timer: ReturnType<typeof setInterval> | undefined;
let frame = 0;
function draw() {
  const pen = canvas.value?.getContext('2d');
  if (pen) drawScene(pen, props.of as Scene, frame);
}
function begin() {
  clearInterval(timer);
  draw();
  if (!props.alive || calm()) return;
  timer = setInterval(() => {
    if (document.hidden) return;
    frame++;
    draw();
  }, 170);
}
onMounted(begin);
watch(() => [props.of, props.alive], begin);
onUnmounted(() => clearInterval(timer));
</script>

<template><canvas ref="canvas" :width="SCENE_WIDTH" :height="SCENE_HEIGHT" class="scene" :class="{ asleep: !alive && !lit }" aria-hidden="true" /></template>

<style scoped>
.scene {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
  object-position: center 72%;
  image-rendering: pixelated;
  transition: filter 0.6s;
}
.asleep {
  filter: saturate(0.35) brightness(0.72);
}
</style>
