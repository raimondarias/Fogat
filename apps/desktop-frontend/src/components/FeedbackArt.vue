<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from 'vue';

import type { FeedbackKind } from '../api';
import { calm } from '../composables/appearance';
import { ART_HEIGHT, ART_WIDTH, drawFeedback } from '../feedbackArt';

/** Decorative: it only moves while it is the chosen one. */
const props = defineProps<{ kind: FeedbackKind; animated?: boolean }>();
const canvas = ref<HTMLCanvasElement | null>(null);
/** Where nothing is half way through. */
const REST = 20;
let frame = REST;
let timer: ReturnType<typeof setInterval> | undefined;

function draw() {
  const context = canvas.value?.getContext('2d');
  if (context) drawFeedback(context, props.kind, frame);
}
function restart() {
  clearInterval(timer);
  draw();
  if (!props.animated || calm.value) return;
  timer = setInterval(() => {
    frame += 1;
    draw();
  }, 90);
}
watch([calm, () => props.kind, () => props.animated], restart);
onMounted(restart);
onBeforeUnmount(() => clearInterval(timer));
</script>

<template>
  <canvas ref="canvas" :width="ART_WIDTH" :height="ART_HEIGHT" class="block w-full" style="image-rendering: pixelated" aria-hidden="true" />
</template>
