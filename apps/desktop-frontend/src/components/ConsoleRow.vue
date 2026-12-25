<script setup lang="ts">
import {
  CheckCircleIcon,
  ChevronRightIcon,
  CircleAlertIcon,
  LogInIcon,
  MessageIcon,
  TriangleAlertIcon,
} from '@orbiont/assets';
import { computed, ref } from 'vue';

import type { Entry } from '../consoleLog';
import { t, tn } from '../i18n';

const props = defineProps<{ entry: Entry; query: string; marked: boolean }>();

/** Each plugin or mod keeps its colour, so that it is easy to follow. */
const tone = computed(() => {
  let sum = 0;
  for (const letter of props.entry.source) sum = (sum * 31 + letter.charCodeAt(0)) % 997;
  return `tone-${sum % 5}`;
});
const opened = ref(false);

const look = computed(() => {
  const { level, kind } = props.entry;
  if (level === 'error') return { icon: CircleAlertIcon, label: t('console.error'), row: 'is-error' };
  if (level === 'warn') return { icon: TriangleAlertIcon, label: t('console.warning'), row: 'is-warn' };
  if (kind === 'ready') return { icon: CheckCircleIcon, label: '', row: 'is-good' };
  if (kind === 'join') return { icon: LogInIcon, label: '', row: 'is-good' };
  if (kind === 'leave') return { icon: LogInIcon, label: '', row: 'is-dim' };
  if (kind === 'chat') return { icon: MessageIcon, label: '', row: 'is-chat' };
  return { icon: null, label: '', row: level === 'debug' ? 'is-dim' : '' };
});

/** A trace opens by itself when what is searched is inside it. */
const showDetails = computed(
  () =>
    opened.value ||
    (props.query !== '' && props.entry.details.some((line) => line.toLowerCase().includes(props.query))),
);

/** Splits a text so that what is searched can be highlighted. */
function parts(text: string): { text: string; hit: boolean }[] {
  if (!props.query) return [{ text, hit: false }];
  const found: { text: string; hit: boolean }[] = [];
  const lower = text.toLowerCase();
  let from = 0;
  for (let at = lower.indexOf(props.query); at >= 0; at = lower.indexOf(props.query, from)) {
    if (at > from) found.push({ text: text.slice(from, at), hit: false });
    from = at + props.query.length;
    found.push({ text: text.slice(at, from), hit: true });
  }
  if (from < text.length) found.push({ text: text.slice(from), hit: false });
  return found;
}
</script>

<template>
  <div class="line" :class="[look.row, { 'is-marked': marked }]" :data-seq="entry.seq">
    <span class="time">{{ entry.time }}</span>
    <span class="mark">
      <component :is="look.icon" v-if="look.icon" class="size-icon-sm" aria-hidden="true" />
      <span v-if="look.label" class="sr-only">{{ look.label }}:</span>
    </span>
    <div class="min-w-0 flex-1">
      <span v-if="entry.source" class="source" :class="tone">{{ entry.source }}</span>
      <template v-for="(part, index) in parts(entry.message)" :key="index">
        <mark v-if="part.hit">{{ part.text }}</mark><template v-else>{{ part.text }}</template>
      </template>
      <template v-if="entry.details.length">
        <button type="button" class="details-button" :aria-expanded="showDetails" @click="opened = !showDetails">
          <ChevronRightIcon class="size-icon-sm transition-transform" :class="showDetails ? 'rotate-90' : ''" aria-hidden="true" />
          {{ tn('console.details', entry.details.length) }}
        </button>
        <div v-if="showDetails" class="details">
          <p v-for="(line, index) in entry.details" :key="index" class="m-0">
            <template v-for="(part, at) in parts(line)" :key="at">
              <mark v-if="part.hit">{{ part.text }}</mark><template v-else>{{ part.text }}</template>
            </template>
          </p>
        </div>
      </template>
    </div>
  </div>
</template>

<style scoped>
.line {
  position: relative;
  display: flex;
  gap: 0.625rem;
  padding: 0.1rem 1rem;
  color: var(--color-text-default);
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}
.line:hover {
  background: color-mix(in srgb, var(--color-text-primary) 5%, transparent);
}
.time {
  flex-shrink: 0;
  width: 4.1rem;
  color: var(--color-text-tertiary);
  font-variant-numeric: tabular-nums;
  user-select: none;
}
.mark {
  display: flex;
  flex-shrink: 0;
  width: 1rem;
  height: 1.3rem;
  align-items: center;
}
.source {
  margin-right: 0.5rem;
  font-weight: 510;
}
.tone-0 {
  color: var(--color-blue);
}
.tone-1 {
  color: var(--color-purple);
}
.tone-2 {
  color: var(--console-teal);
}
.tone-3 {
  color: var(--console-pink);
}
.tone-4 {
  color: var(--console-sand);
}
/* Problems stand out by their text and an edge, not by filling the screen. */
.is-error::before,
.is-warn::before {
  position: absolute;
  inset: 0 auto 0 0;
  width: 3px;
  background: currentColor;
  content: '';
}
.is-error {
  background: color-mix(in srgb, var(--color-red) 8%, transparent);
  color: var(--console-error);
}
.is-warn {
  color: var(--console-warn);
}
.is-good,
.is-good .mark {
  color: var(--color-green);
}
.is-chat {
  color: var(--color-text-primary);
}
.is-chat .mark {
  color: var(--color-blue);
}
.is-dim {
  color: var(--color-text-tertiary);
}
.is-marked {
  outline: 2px solid var(--color-brand);
  outline-offset: -2px;
}
.details-button {
  display: inline-flex;
  align-items: center;
  gap: 0.2rem;
  margin-left: 0.5rem;
  border: 0;
  border-radius: 0.375rem;
  background: var(--surface-4);
  padding: 0.05rem 0.45rem 0.05rem 0.25rem;
  color: var(--color-text-default);
  font: inherit;
  font-size: 0.75rem;
  vertical-align: baseline;
  cursor: pointer;
}
.details-button:hover {
  background: var(--surface-5);
}
.details-button:focus-visible {
  outline: 2px solid var(--color-brand);
}
.details {
  margin: 0.25rem 0;
  border-left: 1px solid var(--surface-5);
  padding-left: 0.75rem;
  color: var(--color-text-default);
  font-size: 0.75rem;
}
mark {
  border-radius: 2px;
  background: #ffb020;
  color: #15171b;
}
</style>
