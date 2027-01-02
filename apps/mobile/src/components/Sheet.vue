<script setup lang="ts">
import { nextTick, onMounted, onUnmounted, ref } from 'vue';

import { onBack } from '../here';
import { calm } from '../motion';

/** A panel from the bottom, within reach of the thumb. It closes by pulling it down. */
defineProps<{ title: string; tall?: boolean }>();
const emit = defineEmits<{ close: [] }>();
const dialog = ref<HTMLDialogElement>();
onMounted(() => dialog.value?.showModal());
onUnmounted(onBack(() => emit('close')));

const heading = ref<HTMLElement>();
/** For a sheet whose content became another: back to the top, and read from its title. */
async function restart() {
  await nextTick();
  dialog.value?.scrollTo(0, 0);
  heading.value?.setAttribute('tabindex', '-1');
  heading.value?.focus({ preventScroll: true });
}
defineExpose({ restart });

const pulled = ref(0);
const held = ref(false);
let from = 0;
let since = 0;
function grab(event: PointerEvent) {
  [from, since, held.value] = [event.clientY, event.timeStamp, true];
  (event.currentTarget as Element).setPointerCapture(event.pointerId);
}
function pull(event: PointerEvent) {
  if (held.value) pulled.value = Math.max(0, event.clientY - from);
}
function drop(event: PointerEvent) {
  if (!held.value) return;
  held.value = false;
  const fast = pulled.value / Math.max(event.timeStamp - since, 1) > 0.5;
  if (event.type === 'pointerup' && (pulled.value > 110 || (fast && pulled.value > 24))) emit('close');
  else pulled.value = 0;
}
</script>

<template>
  <dialog
    ref="dialog"
    :aria-label="title"
    :class="{ held, tall, footed: $slots.foot }"
    :style="pulled ? { translate: `0 ${pulled}px` } : undefined"
    @cancel.prevent="emit('close')"
    @click.self="emit('close')"
  >
    <div class="handle" :class="{ still: calm() }" @pointerdown="grab" @pointermove="pull" @pointerup="drop" @pointercancel="drop">
      <span class="grip" aria-hidden="true" />
      <h2 ref="heading" class="title">{{ title }}</h2>
    </div>
    <div class="body arrive"><slot /></div>
    <footer v-if="$slots.foot" class="foot"><slot name="foot" /></footer>
  </dialog>
</template>

<style scoped>
dialog {
  width: calc(100% - 1rem);
  max-width: 40rem;
  max-height: 86dvh;
  margin: auto auto calc(0.5rem + var(--safe-bottom));
  padding: 0;
  border: 1px solid var(--line);
  border-radius: 1.75rem;
  background: var(--card);
  color: var(--text);
  box-shadow: var(--shade);
  overflow-y: auto;
  overscroll-behavior: contain;
}
/* Almost the whole screen, and it does not jump as its content changes. */
dialog.tall {
  height: 94dvh;
  max-height: 94dvh;
}
dialog:not(.held) {
  transition: translate 0.4s var(--spring), transform 0.42s var(--ease);
}
dialog::backdrop {
  background: rgb(0 0 0 / 0.55);
  /* Without a layer of its own, Android paints it several times behind a long list. */
  will-change: transform;
}
.handle {
  position: sticky;
  top: 0;
  z-index: 1;
  padding: 0.625rem 1.25rem 0.75rem;
  background: var(--card);
  touch-action: none;
}
.grip {
  display: block;
  width: 2.25rem;
  height: 0.25rem;
  margin: 0 auto 0.875rem;
  border-radius: 1rem;
  background: var(--soft);
  opacity: 0.5;
  transition: width 0.25s var(--ease), opacity 0.25s;
}
.held .grip {
  width: 3rem;
  opacity: 0.9;
}
.body {
  display: flex;
  flex-direction: column;
  gap: 1rem;
  padding: 0.25rem 1.25rem 1.25rem;
  overflow-wrap: anywhere;
}
.title {
  overflow-wrap: anywhere;
}
.title:focus {
  outline: none;
}
/* The foot stays in sight, and at the bottom even with little above it. */
dialog[open].footed {
  display: flex;
  flex-direction: column;
  /* What gets the focus is not left behind the foot. */
  scroll-padding-bottom: 5rem;
}
.footed > * {
  flex-shrink: 0;
}
.footed > .body {
  flex-grow: 1;
}
.foot {
  position: sticky;
  bottom: 0;
  z-index: 1;
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
  padding: 0.75rem 1.25rem;
  border-top: 1px solid var(--line);
  background: var(--card);
}
</style>
