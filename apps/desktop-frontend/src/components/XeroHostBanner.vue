<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from 'vue';

import { openLink } from '../api';
import { calm } from '../composables/appearance';
import { run } from '../composables/servers';
import { t } from '../i18n';
import { drawXeroHost, MARK_HEIGHT, MARK_PATH, MARK_WIDTH, XERO_HEIGHT, XERO_WIDTH } from '../xeroHostScene';

/** Who makes Fogat, and where a server can be on all day. */
const props = defineProps<{ compact?: boolean }>();
const canvas = ref<HTMLCanvasElement | null>(null);
let timer: ReturnType<typeof setInterval> | undefined;
let frame = 0;

function draw() {
  const context = canvas.value?.getContext('2d');
  if (!context) return;
  drawXeroHost(
    (x, y, w, h, color) => {
      context.fillStyle = color;
      context.fillRect(x, y, w, h);
    },
    frame,
    calm.value,
  );
}

function restart() {
  clearInterval(timer);
  draw();
  if (calm.value || props.compact) return;
  timer = setInterval(() => {
    if (document.hidden) return;
    frame += 1;
    draw();
  }, 90);
}

watch([calm, () => props.compact], restart, { flush: 'post' });
onMounted(restart);
onBeforeUnmount(() => clearInterval(timer));
</script>

<template>
  <button
    type="button"
    class="xero"
    :class="compact ? 'is-compact' : ''"
    :aria-label="t('xero.open')"
    :title="compact ? t('xero.open') : undefined"
    @click="run(() => openLink('xerohost'))"
  >
    <svg v-if="compact" :viewBox="`0 0 ${MARK_WIDTH} ${MARK_HEIGHT}`" :width="MARK_WIDTH" :height="MARK_HEIGHT" shape-rendering="crispEdges" aria-hidden="true">
      <path fill="#ff0000" :d="MARK_PATH" />
    </svg>
    <template v-else>
      <span class="art" :style="{ height: `${XERO_HEIGHT * 2}px` }">
        <!-- Always twice its size: what does not fit is cut at the sides. -->
        <canvas
          ref="canvas"
          :width="XERO_WIDTH"
          :height="XERO_HEIGHT"
          :style="{ width: `${XERO_WIDTH * 2}px`, height: `${XERO_HEIGHT * 2}px` }"
          aria-hidden="true"
        />
      </span>
      <span class="says short:!hidden">{{ t('xero.text') }}</span>
    </template>
  </button>
</template>

<style scoped>
.xero {
  display: block;
  width: 100%;
  overflow: hidden;
  border: 1px solid #42111a;
  border-radius: 0.875rem;
  background: #0f0a10;
  padding: 0;
  cursor: pointer;
  transition: border-color 0.15s;
}
.xero:hover {
  border-color: #c4141a;
}
.xero.is-compact {
  display: flex;
  height: 2.75rem;
  align-items: center;
  justify-content: center;
}
.art {
  position: relative;
  display: block;
  overflow: hidden;
}
canvas {
  position: absolute;
  left: 50%;
  top: 0;
  max-width: none;
  margin-left: -160px;
  image-rendering: pixelated;
}
.says {
  display: block;
  padding: 0.5rem 0.75rem 0.625rem;
  color: #f3e9ea;
  font-size: 0.8125rem;
  font-weight: 500;
  line-height: 1.3;
  text-align: center;
}
</style>
