<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue';

import type { MetricRange } from '../api';
import { locale, t } from '../i18n';

/** One measure over time: the average as a line, the peak as a soft band. */
const props = defineProps<{
  label: string;
  points: { at: number; avg: number; max: number }[];
  from: number;
  to: number;
  /** Seconds each point covers; a missing one is a gap. */
  stretch: number;
  range: MetricRange;
  format: (value: number) => string;
  /** Fixed top of the scale. */
  ceiling?: number;
  limit?: number | null;
  /** Whole numbers that change in steps. */
  whole?: boolean;
}>();
/** The moment pointed at, shared by every chart of the page. */
const hover = defineModel<number | null>('hover', { required: true });

const HEIGHT = 140;
const LEFT = 60;
const RIGHT = 8;
const TOP = 8;
const BOTTOM = 20;
const floor = HEIGHT - BOTTOM;

const root = ref<HTMLElement | null>(null);
const width = ref(600);
let observer: ResizeObserver | undefined;
onMounted(() => {
  observer = new ResizeObserver(([entry]) => (width.value = Math.max(entry?.contentRect.width ?? 0, LEFT + 80)));
  if (root.value) observer.observe(root.value);
});
onUnmounted(() => observer?.disconnect());

const scale = computed(() => {
  const highest = props.ceiling ?? Math.max(props.limit ?? 0, ...props.points.map((point) => point.max), 1);
  const rough = highest / 4;
  const power = 10 ** Math.floor(Math.log10(rough));
  const nice = [1, 2, 2.5, 5, 10].map((one) => one * power).find((one) => one >= rough) ?? rough;
  const step = props.whole ? Math.max(1, Math.ceil(nice)) : nice;
  const top = Math.ceil(highest / step) * step;
  return { top, ticks: Array.from({ length: Math.round(top / step) + 1 }, (_, index) => index * step) };
});

const x = (time: number) => LEFT + ((time - props.from) / (props.to - props.from)) * (width.value - LEFT - RIGHT);
const y = (value: number) => floor - (Math.min(value, scale.value.top) / scale.value.top) * (floor - TOP);

const segments = computed(() => {
  const groups: (typeof props.points)[] = [];
  let last = -Infinity;
  for (const point of props.points) {
    if (point.at - last > props.stretch) groups.push([]);
    groups.at(-1)?.push(point);
    last = point.at;
  }
  return groups.map((points) => {
    // In steps each value holds its whole stretch; otherwise it sits in the middle.
    const places = (value: 'avg' | 'max') =>
      points.flatMap((point) => {
        const at = props.whole || points.length === 1 ? [point.at, point.at + props.stretch] : [point.at + props.stretch / 2];
        return at.map((time) => `${x(time).toFixed(1)},${y(point[value]).toFixed(1)}`);
      });
    const average = places('avg');
    return { line: `M${average.join('L')}`, band: `M${places('max').join('L')}L${average.reverse().join('L')}Z` };
  });
});

const timeTicks = computed(() => {
  const wide = width.value > 520;
  const date = new Date(props.from * 1000);
  const [minutes, hours, days] = {
    '1h': [wide ? 10 : 20, 0, 0],
    '24h': [0, wide ? 4 : 8, 0],
    '7d': [0, 0, wide ? 1 : 2],
    '30d': [0, 0, wide ? 5 : 10],
  }[props.range] as [number, number, number];
  if (minutes) date.setMinutes(Math.ceil(date.getMinutes() / minutes) * minutes, 0, 0);
  else if (hours) date.setHours(Math.ceil((date.getHours() + 1) / hours) * hours, 0, 0, 0);
  else date.setHours(24, 0, 0, 0);
  const style = new Intl.DateTimeFormat(
    locale.value,
    days ? { day: 'numeric', month: 'short' } : { hour: 'numeric', minute: '2-digit' },
  );
  const ticks: { at: number; text: string }[] = [];
  while (date.getTime() / 1000 < props.to) {
    ticks.push({ at: date.getTime() / 1000, text: style.format(date) });
    if (minutes) date.setMinutes(date.getMinutes() + minutes);
    else if (hours) date.setHours(date.getHours() + hours);
    else date.setDate(date.getDate() + days);
  }
  return ticks.filter((tick) => x(tick.at) > LEFT + 16 && x(tick.at) < width.value - 24);
});

const moment = (time: number) =>
  new Intl.DateTimeFormat(locale.value, {
    day: 'numeric',
    month: 'short',
    hour: 'numeric',
    minute: '2-digit',
  }).format(time * 1000);

const current = computed(() => props.points.find((point) => point.at === hover.value));
const marker = computed(() => (hover.value === null ? null : x(hover.value + props.stretch / 2)));
const described = computed(() =>
  current.value
    ? `${moment(current.value.at)}. ${t('metrics.average')}: ${props.format(current.value.avg)}. ${t('metrics.peak')}: ${props.format(current.value.max)}`
    : '',
);

const summary = computed(() => {
  if (!props.points.length) return props.label;
  const average = props.points.reduce((sum, point) => sum + point.avg, 0) / props.points.length;
  return t('metrics.chart', {
    label: props.label,
    avg: props.format(props.whole ? Math.round(average * 10) / 10 : average),
    peak: props.format(Math.max(...props.points.map((point) => point.max))),
  });
});

function onMove(event: PointerEvent) {
  const box = (event.currentTarget as Element).getBoundingClientRect();
  const pointed = event.clientX - box.left;
  let nearest: number | null = null;
  let distance = Infinity;
  for (const point of props.points) {
    const away = Math.abs(x(point.at + props.stretch / 2) - pointed);
    if (away < distance) [nearest, distance] = [point.at, away];
  }
  hover.value = nearest;
}

const focused = ref(false);
function onFocus() {
  focused.value = true;
  if (!current.value) hover.value = props.points.at(-1)?.at ?? null;
}
function onBlur() {
  focused.value = false;
  hover.value = null;
}
function onKey(event: KeyboardEvent) {
  const last = props.points.length - 1;
  const index = props.points.findIndex((point) => point.at === hover.value);
  const next = {
    ArrowLeft: index < 0 ? last : index - 1,
    ArrowRight: index < 0 ? last : index + 1,
    Home: 0,
    End: last,
  }[event.key];
  if (next === undefined) return;
  event.preventDefault();
  hover.value = props.points[Math.min(Math.max(next, 0), last)]?.at ?? null;
}
</script>

<template>
  <div ref="root" class="relative">
    <div
      class="plot"
      tabindex="0"
      role="img"
      :aria-label="summary"
      @pointermove="onMove"
      @pointerleave="focused || (hover = null)"
      @focus="onFocus"
      @blur="onBlur"
      @keydown="onKey"
    >
      <svg :viewBox="`0 0 ${width} ${HEIGHT}`" :height="HEIGHT" class="block w-full" aria-hidden="true">
        <g v-for="tick in scale.ticks" :key="tick">
          <line :x1="LEFT" :x2="width - RIGHT" :y1="y(tick)" :y2="y(tick)" class="grid-line" />
          <text :x="LEFT - 8" :y="y(tick) + 3.5" class="axis" text-anchor="end">{{ format(tick) }}</text>
        </g>
        <text v-for="tick in timeTicks" :key="tick.at" :x="x(tick.at)" :y="HEIGHT - 5" class="axis" text-anchor="middle">
          {{ tick.text }}
        </text>
        <line v-if="limit" :x1="LEFT" :x2="width - RIGHT" :y1="y(limit)" :y2="y(limit)" class="limit" />
        <template v-for="(segment, index) in segments" :key="index">
          <path :d="segment.band" class="band" />
          <path :d="segment.line" class="average" />
        </template>
        <template v-if="marker !== null">
          <line :x1="marker" :x2="marker" :y1="TOP" :y2="floor" class="marker" />
          <circle v-if="current" :cx="marker" :cy="y(current.avg)" r="3.5" class="dot" />
        </template>
      </svg>
    </div>
    <div
      v-if="current && marker !== null"
      class="tip"
      aria-hidden="true"
      :style="marker > width / 2 ? { right: `${width - marker + 8}px` } : { left: `${marker + 8}px` }"
    >
      <p class="m-0 text-tertiary">{{ moment(current.at) }}</p>
      <p class="m-0">{{ t('metrics.average') }}: {{ format(current.avg) }}</p>
      <p class="m-0">{{ t('metrics.peak') }}: {{ format(current.max) }}</p>
    </div>
    <p class="sr-only" aria-live="polite">{{ focused ? described : '' }}</p>
  </div>
</template>

<style scoped>
.plot {
  border-radius: 0.5rem;
}
.plot:focus-visible {
  outline: 2px solid var(--color-brand);
  outline-offset: 2px;
}
.grid-line {
  stroke: var(--surface-5);
  stroke-width: 1;
  opacity: 0.6;
}
.axis {
  fill: var(--color-text-tertiary);
  font-size: 0.6875rem;
}
.average {
  fill: none;
  stroke: var(--color-brand);
  stroke-width: 2;
  stroke-linejoin: round;
  stroke-linecap: round;
}
.band {
  fill: var(--color-brand);
  fill-opacity: 0.18;
}
.limit {
  stroke: var(--color-text-tertiary);
  stroke-width: 1;
  stroke-dasharray: 4 4;
}
.marker {
  stroke: var(--color-text-tertiary);
  stroke-width: 1;
}
.dot {
  fill: var(--color-brand);
  stroke: var(--surface-2);
  stroke-width: 1.5;
}
.tip {
  position: absolute;
  top: 0.25rem;
  z-index: 10;
  border: 1px solid var(--surface-5);
  border-radius: 0.5rem;
  background: var(--surface-4);
  padding: 0.25rem 0.5rem;
  color: var(--color-text-primary);
  font-size: 0.75rem;
  white-space: nowrap;
  pointer-events: none;
}
</style>
