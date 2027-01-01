<script setup lang="ts">
import { XIcon } from '@orbiont/assets';
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';

import { calm } from '../composables/appearance';
import type { ServerRecord } from '../api';
import { useModal } from '../composables/modal';
import { pending, progress } from '../composables/servers';
import { splitProgress } from '../composables/tasks';
import { t } from '../i18n';
import { drawInstall } from '../installScene';
import { softwareIcon } from '../softwareIcons';

/** Fills the window while a server is installed or changes its version. */
const props = defineProps<{ server: ServerRecord }>();
const emit = defineEmits<{ leave: [] }>();
useModal(() => emit('leave'));

const title = computed(() => {
  const action = pending.value[props.server.id];
  if (action === 'version') return t('install.changing', { name: props.server.name });
  if (action === 'reinstall') return t('reinstall.doing', { name: props.server.name });
  if (action === 'software') return t('install.software', { name: props.server.name });
  if (action === 'modpack') return t('install.modpack', { name: props.server.name });
  return t('install.installing', { name: props.server.name });
});

/** The messages of a download are "what it is" and then its percentages. */
const step = ref('');
const percent = ref<number | null>(null);
watch(
  () => progress.value[props.server.id] ?? '',
  (message) => {
    const now = splitProgress(message);
    percent.value = now.percent;
    // The percentages of a file do not say which one it is.
    if (!step.value || !/^Downloading… /.test(message)) step.value = now.step;
  },
  { immediate: true },
);

const leave = ref<HTMLElement | null>(null);
const canvas = ref<HTMLCanvasElement | null>(null);
watch(calm, restart);
let timer: ReturnType<typeof setInterval> | undefined;
let frame = 0;

function draw() {
  const element = canvas.value;
  const context = element?.getContext('2d');
  if (!element || !context) return;
  // Whole pixels, about as many as fit a house and its surroundings.
  const scale = Math.max(3, Math.round(window.innerHeight / 125));
  const [width, height] = [Math.ceil(window.innerWidth / scale), Math.ceil(window.innerHeight / scale)];
  if (element.width !== width || element.height !== height) {
    element.width = width;
    element.height = height;
    element.style.width = `${width * scale}px`;
    element.style.height = `${height * scale}px`;
  }
  drawInstall(context, width, height, props.server.kind, calm.value ? null : frame);
}
function restart() {
  clearInterval(timer);
  draw();
  if (calm.value) return;
  timer = setInterval(() => {
    if (document.hidden) return;
    frame += 1;
    draw();
  }, 70);
}
onMounted(async () => {
  restart();
  window.addEventListener('resize', draw);
  await nextTick();
  leave.value?.focus({ preventScroll: true });
});
onBeforeUnmount(() => {
  clearInterval(timer);
  window.removeEventListener('resize', draw);
});
</script>

<template>
  <Teleport to="body">
    <div data-tauri-drag-region class="install fixed inset-0 z-20 overflow-hidden" role="dialog" aria-modal="true" aria-labelledby="install-title">
      <canvas ref="canvas" class="art pointer-events-none absolute bottom-0 left-0 block" aria-hidden="true" />
      <button ref="leave" type="button" class="leave" :aria-label="t('install.leave')" :title="t('install.leave')" @click="emit('leave')">
        <XIcon class="size-icon" aria-hidden="true" />
      </button>
      <div class="absolute inset-x-0 bottom-[var(--safe-bottom)] flex justify-center p-6">
        <div class="card w-full max-w-xl rounded-3xl p-5 text-white">
          <div class="flex items-center gap-4">
            <img :src="softwareIcon(server.kind)" alt="" class="size-12 shrink-0 object-contain" />
            <div class="min-w-0 flex-1">
              <h1 id="install-title" class="m-0 break-words text-xl font-bold">{{ title }}</h1>
              <p class="m-0 mt-0.5 truncate text-[#d6d9df]" aria-live="polite">{{ step || t('install.preparing') }}</p>
            </div>
            <span v-if="percent !== null" class="shrink-0 text-lg font-bold tabular-nums">{{ percent }}%</span>
          </div>
          <div
            class="bar mt-4"
            role="progressbar"
            :aria-label="title"
            aria-valuemin="0"
            aria-valuemax="100"
            :aria-valuenow="percent ?? undefined"
          >
            <span :class="percent === null ? 'bar-waiting' : ''" :style="percent === null ? {} : { width: `${percent}%` }" />
          </div>
          <p class="m-0 mt-3 text-sm text-[#b9bec8]">{{ t('install.leaveHint') }}</p>
        </div>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.install {
  background: #15171b;
  animation: appear 0.25s ease-out;
}
.art {
  image-rendering: pixelated;
}
.card {
  background: rgb(21 23 27 / 0.92);
  box-shadow: 0 12px 40px rgb(0 0 0 / 0.4);
}
.leave {
  position: absolute;
  top: calc(1rem + var(--safe-top));
  inset-inline-end: 1.25rem;
  display: inline-flex;
  width: 2.75rem;
  height: 2.75rem;
  align-items: center;
  justify-content: center;
  border: 0;
  border-radius: 999px;
  background: rgb(21 23 27 / 0.85);
  color: #ffffff;
  cursor: pointer;
}
.leave:hover {
  background: #15171b;
}
.bar {
  height: 0.5rem;
  overflow: hidden;
  border-radius: 999px;
  background: #42444a;
}
.bar > span {
  display: block;
  height: 100%;
  border-radius: 999px;
  background: var(--color-brand);
  transition: width 0.2s ease-out;
}
.bar-waiting {
  width: 35%;
  animation: slide 1.4s ease-in-out infinite alternate;
}
@keyframes slide {
  to {
    transform: translateX(calc(var(--way) * 186%));
  }
}
</style>
