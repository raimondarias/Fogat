<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from 'vue';

import { openLink } from '../api';
import { Builder, BUILDER_HEIGHT } from '../builderScene';
import { calm } from '../composables/appearance';
import { run } from '../composables/servers';
import { t } from '../i18n';

/** Somebody building over the line of the sidebar, who takes you to XeroHost. */
const button = ref<HTMLElement | null>(null);
const canvas = ref<HTMLCanvasElement | null>(null);
let builder: Builder | undefined;
let timer: ReturnType<typeof setInterval> | undefined;

function draw() {
  const context = canvas.value?.getContext('2d');
  if (context) builder?.draw(context);
}

function fit() {
  const element = canvas.value;
  // Always twice its size. Without room there is nobody.
  const width = Math.floor((button.value?.clientWidth ?? 0) / 2);
  if (!element || width < 100 || element.width === width) return;
  element.width = width;
  element.style.width = `${width * 2}px`;
  if (builder) builder.resize(width);
  else builder = new Builder(width);
  if (calm.value) builder.still();
  draw();
}

function restart() {
  clearInterval(timer);
  if (calm.value) {
    builder?.still();
    draw();
    return;
  }
  timer = setInterval(() => {
    if (document.hidden || !button.value?.clientWidth) return;
    builder?.tick();
    draw();
  }, 80);
}

const resized = new ResizeObserver(fit);
watch(calm, restart);
onMounted(() => {
  fit();
  restart();
  if (button.value) resized.observe(button.value);
});
onBeforeUnmount(() => {
  clearInterval(timer);
  resized.disconnect();
});
</script>

<template>
  <div class="spare">
    <button ref="button" type="button" class="builder" :aria-label="`XeroHost. ${t('xero.open')}`" :title="t('xero.open')" @click="run(() => openLink('xerohost'))">
      <canvas ref="canvas" :height="BUILDER_HEIGHT" :style="{ height: `${BUILDER_HEIGHT * 2}px` }" aria-hidden="true" />
    </button>
  </div>
</template>

<style scoped>
.builder {
  display: block;
  width: 100%;
  flex-shrink: 0;
  border: 0;
  background: none;
  padding: 0;
  cursor: pointer;
}
canvas {
  display: block;
  image-rendering: pixelated;
}
/* What the menu leaves free, which comes first: without room there is nobody. */
.spare {
  display: flex;
  min-height: 0;
  flex: 1 100000 92px;
  align-items: flex-end;
  overflow: hidden;
  container-type: size;
}
@container (height < 92px) {
  .builder {
    display: none;
  }
}
</style>
