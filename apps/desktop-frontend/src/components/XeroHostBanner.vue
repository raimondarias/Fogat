<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';

import { openLink } from '../api';
import { calm } from '../composables/appearance';
import { run } from '../composables/servers';
import { locale, t } from '../i18n';
import { canDraw } from '../pixelFont';
import { drawXeroHost, MARK_HEIGHT, MARK_PATH, MARK_WIDTH, XERO_HEIGHT, XERO_LOW_HEIGHT } from '../xeroHostScene';

/** Who makes Fogat, and where a server can be on all day. */
const props = defineProps<{ compact?: boolean }>();
const button = ref<HTMLElement | null>(null);
const canvas = ref<HTMLCanvasElement | null>(null);
const low = matchMedia('(max-height: 720px)');
/** In pixels when its letters exist; otherwise the page writes them. */
const drawn = computed(() => canDraw(t('xero.world') + t('xero.awake')));
let timer: ReturnType<typeof setInterval> | undefined;
let frame = 0;

function draw() {
  const element = canvas.value;
  const context = element?.getContext('2d');
  if (!element || !context || !button.value) return;
  // Always twice its size, as wide as fits.
  const width = Math.floor(button.value.clientWidth / 2);
  const height = low.matches ? XERO_LOW_HEIGHT : XERO_HEIGHT;
  if (element.width !== width || element.height !== height) {
    element.width = width;
    element.height = height;
    element.style.width = `${width * 2}px`;
    element.style.height = `${height * 2}px`;
  }
  drawXeroHost(context, drawn.value ? [t('xero.world'), t('xero.awake')] : null, frame, calm.value);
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

const resized = new ResizeObserver(draw);
watch([calm, locale, () => props.compact], restart, { flush: 'post' });
onMounted(() => {
  restart();
  low.addEventListener('change', draw);
  if (button.value) resized.observe(button.value);
});
onBeforeUnmount(() => {
  clearInterval(timer);
  low.removeEventListener('change', draw);
  resized.disconnect();
});
</script>

<template>
  <button
    ref="button"
    type="button"
    class="xero"
    :class="compact ? 'is-compact' : ''"
    :aria-label="`${t('xero.world')} ${t('xero.awake')}. ${t('xero.open')}`"
    :title="t('xero.open')"
    @click="run(() => openLink('xerohost'))"
  >
    <svg v-if="compact" :viewBox="`0 0 ${MARK_WIDTH} ${MARK_HEIGHT}`" :width="MARK_WIDTH" :height="MARK_HEIGHT" shape-rendering="crispEdges" aria-hidden="true">
      <path fill="#ff0000" :d="MARK_PATH" />
    </svg>
    <canvas v-else ref="canvas" aria-hidden="true" />
    <span v-if="!compact && !drawn" class="says" aria-hidden="true">{{ t('xero.world') }}<span>{{ t('xero.awake') }}</span></span>
  </button>
</template>

<style scoped>
.says {
  position: absolute;
  inset: auto 0 0.75rem;
  color: #ffffff;
  font-size: 0.8125rem;
  font-weight: 650;
  line-height: 1.25rem;
  text-align: center;
}
.says > span {
  display: block;
  color: #ff4a40;
}
/* The low drawing has no room for them. */
@media (max-height: 720px) {
  .says {
    display: none;
  }
}
.xero {
  position: relative;
  display: block;
  width: 100%;
  border: 0;
  border-radius: 0.5rem;
  background: none;
  padding: 0;
  cursor: pointer;
  transition: filter 0.15s;
}
.xero:hover {
  filter: brightness(1.12);
}
.xero.is-compact {
  display: flex;
  height: 2.75rem;
  align-items: center;
  justify-content: center;
}
canvas {
  display: block;
  margin: 0 auto;
  image-rendering: pixelated;
}
</style>
