<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue';

/** Trend of one number that has its value written next to it. */
const props = defineProps<{
  values: number[];
  /** Top of the scale, so that a small change does not look like a big one. */
  max: number;
  label: string;
  /** What to show for the point under the pointer. */
  describe: (index: number) => string;
}>();

const root = ref<HTMLElement | null>(null);
/** Drawn at its real size, so that its line and dot never look squashed. */
const width = ref(120);
let observer: ResizeObserver | undefined;
onMounted(() => {
  observer = new ResizeObserver(([entry]) => (width.value = Math.max(entry?.contentRect.width ?? 0, 40)));
  if (root.value) observer.observe(root.value);
});
onUnmounted(() => observer?.disconnect());

const HEIGHT = 32;
const PAD = 4;
/** The line enters from the right and takes this many to fill the width. */
const SLOTS = 60;

const shown = computed(() => props.values.slice(-SLOTS));
const points = computed(() =>
  shown.value.map((value, index) => ({
    x: width.value - PAD - (shown.value.length - 1 - index) * ((width.value - PAD * 2) / (SLOTS - 1)),
    y: HEIGHT - PAD - (Math.min(value, props.max) / (props.max || 1)) * (HEIGHT - PAD * 2),
  })),
);
const line = computed(() => points.value.map(({ x, y }) => `${x.toFixed(1)},${y.toFixed(1)}`).join(' '));

const hovered = ref<number | null>(null);
const current = computed(() => points.value[hovered.value ?? points.value.length - 1]);

function onMove(event: PointerEvent) {
  const box = (event.currentTarget as Element).getBoundingClientRect();
  const x = ((event.clientX - box.left) / box.width) * width.value;
  let nearest: number | null = null;
  points.value.forEach((point, index) => {
    if (nearest === null || Math.abs(point.x - x) < Math.abs((points.value[nearest]?.x ?? 0) - x)) nearest = index;
  });
  hovered.value = nearest;
}
</script>

<template>
  <div ref="root" class="relative" @pointermove="onMove" @pointerleave="hovered = null">
    <svg :viewBox="`0 0 ${width} ${HEIGHT}`" class="block h-8 w-full" role="img" :aria-label="label">
      <line :x1="PAD" :x2="width - PAD" :y1="HEIGHT - PAD" :y2="HEIGHT - PAD" class="base" />
      <polyline v-if="points.length > 1" :points="line" class="trend" />
      <circle v-if="current" :cx="current.x" :cy="current.y" r="3.5" class="dot" />
    </svg>
    <span v-if="hovered !== null && shown.length" class="tip" aria-hidden="true">
      {{ describe(values.length - shown.length + hovered) }}
    </span>
  </div>
</template>

<style scoped>
.base {
  stroke: var(--surface-5);
  stroke-width: 1;
}
.trend {
  fill: none;
  stroke: var(--color-text-tertiary);
  stroke-width: 2;
  stroke-linecap: round;
  stroke-linejoin: round;
}
.dot {
  fill: var(--color-brand);
  stroke: var(--surface-2);
  stroke-width: 1.5;
}
.tip {
  position: absolute;
  right: 0;
  bottom: calc(100% + 0.25rem);
  z-index: 10;
  border: 1px solid var(--surface-5);
  border-radius: 0.5rem;
  background: var(--surface-4);
  padding: 0.15rem 0.5rem;
  color: var(--color-text-primary);
  font-size: 0.75rem;
  white-space: nowrap;
  pointer-events: none;
}
</style>
