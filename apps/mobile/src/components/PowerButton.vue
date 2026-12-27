<script setup lang="ts">
import { Play, Square } from 'lucide-vue-next';

/** On and off, with a ring that says how it is. */
defineProps<{ look: 'on' | 'wait' | 'off' | 'bad'; running: boolean; label: string; disabled: boolean }>();
defineEmits<{ press: [] }>();
</script>

<template>
  <button type="button" class="power" :class="[look, { running }]" :disabled="disabled" @click="$emit('press')">
    <span class="circle">
      <svg viewBox="0 0 100 100" class="ring" aria-hidden="true">
        <circle cx="50" cy="50" r="47" class="track" />
        <circle cx="50" cy="50" r="47" class="arc" pathLength="100" />
      </svg>
      <span class="wave" aria-hidden="true" />
      <span class="face">
        <Transition name="turn" mode="out-in">
          <Square v-if="running" :size="30" fill="currentColor" aria-hidden="true" />
          <Play v-else :size="34" fill="currentColor" class="nudge" aria-hidden="true" />
        </Transition>
      </span>
    </span>
    <span class="label">{{ label }}</span>
  </button>
</template>

<style scoped>
.power {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 0.625rem;
  color: var(--strong);
  font-weight: 600;
}
.circle {
  position: relative;
  display: grid;
  place-items: center;
  width: 8rem;
  height: 8rem;
  transition: transform 0.45s var(--spring);
}
.power:active:not(:disabled) .circle {
  transform: scale(0.92);
  transition-duration: 0.1s;
}
.ring {
  position: absolute;
  inset: 0;
  transform: rotate(-90deg);
}
circle {
  fill: none;
  stroke-width: 3;
}
.track {
  stroke: var(--line);
}
.arc {
  stroke: var(--soft);
  stroke-linecap: round;
  stroke-dasharray: 0 100;
  transition: stroke-dasharray 0.8s var(--ease), stroke 0.4s;
}
.off .arc {
  opacity: 0;
}
.on .arc {
  stroke: var(--good);
  stroke-dasharray: 100 0;
}
.wait .arc {
  stroke: var(--warn);
  stroke-dasharray: 26 74;
}
.wait .ring {
  animation: round 1.3s linear infinite;
}
.bad .arc {
  stroke: var(--bad);
  stroke-dasharray: 100 0;
}
@keyframes round {
  from {
    transform: rotate(-90deg);
  }
  to {
    transform: rotate(270deg);
  }
}
.wave {
  position: absolute;
  inset: 0.25rem;
  border: 2px solid var(--good);
  border-radius: 50%;
  opacity: 0;
}
.on .wave {
  animation: wave 3s ease-out infinite;
}
@keyframes wave {
  0% {
    opacity: 0.55;
    transform: scale(1);
  }
  70%,
  100% {
    opacity: 0;
    transform: scale(1.28);
  }
}
.face {
  display: grid;
  place-items: center;
  width: 6.25rem;
  height: 6.25rem;
  border-radius: 50%;
  background: var(--brand);
  color: var(--on-brand);
  transition: background-color 0.4s, color 0.4s, opacity 0.3s;
}
.running .face {
  background: var(--raised);
  color: var(--strong);
}
.power:disabled .face {
  opacity: 0.5;
}
.nudge {
  margin-inline-start: 0.25rem;
}
.turn-enter-active,
.turn-leave-active {
  transition: transform 0.22s var(--ease), opacity 0.16s;
}
.turn-enter-from,
.turn-leave-to {
  opacity: 0;
  transform: scale(0.4) rotate(-40deg);
}
</style>
