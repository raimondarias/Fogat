<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from 'vue';

import { calm } from '../composables/appearance';
import { drawScene, SCENE_HEIGHT, SCENE_WIDTH, type Scene } from '../pixelScenes';

/** Decorative banner that fills its container. It only moves while it can be seen. */
const props = defineProps<{ scene: string; animated?: boolean }>();
const canvas = ref<HTMLCanvasElement | null>(null);
watch(calm, restart);
let timer: ReturnType<typeof setInterval> | undefined;
let frame = 0;
let seen = false;
let watcher: IntersectionObserver | undefined;

function draw() {
  const context = canvas.value?.getContext('2d');
  if (context) drawScene(context, props.scene as Scene, frame);
}

function restart() {
  clearInterval(timer);
  draw();
  if (!props.animated || calm.value || !seen) return;
  timer = setInterval(() => {
    if (document.hidden) return;
    frame += 1;
    draw();
  }, 170);
}

watch(() => props.scene, restart);
onMounted(() => {
  restart();
  if (!props.animated || !canvas.value) return;
  watcher = new IntersectionObserver((entries) => {
    seen = entries.at(-1)?.isIntersecting ?? false;
    restart();
  });
  watcher.observe(canvas.value);
});
onBeforeUnmount(() => {
  watcher?.disconnect();
  clearInterval(timer);
});
</script>

<template>
  <canvas
    ref="canvas"
    :width="SCENE_WIDTH"
    :height="SCENE_HEIGHT"
    class="block size-full object-cover"
    style="image-rendering: pixelated; object-position: center 72%"
    aria-hidden="true"
  />
</template>
