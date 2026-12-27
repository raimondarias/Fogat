<script setup lang="ts" generic="T extends string">
import type { Component } from 'vue';

import { buzz } from '../motion';

/** The menu that floats over the bottom of the page. */
const props = defineProps<{ items: { id: T; label: string; icon: Component; count?: number }[]; now: T; label: string; hidden: boolean; /** Going to where one already is makes sense. */ again?: boolean }>();
const emit = defineEmits<{ go: [id: T] }>();
function go(id: T) {
  if (id === props.now && !props.again) return;
  buzz();
  emit('go', id);
}
</script>

<template>
  <nav class="dock" :class="{ hidden }" :aria-label="label" :inert="hidden">
    <span class="mark" aria-hidden="true" :style="{ width: `calc((100% - 0.75rem) / ${items.length})`, transform: `translateX(calc(var(--way) * ${items.findIndex((i) => i.id === now) * 100}%))` }"><span /></span>
    <button v-for="item in items" :key="item.id" type="button" class="to" :class="item.id === now ? 'now' : ''" :aria-current="item.id === now ? 'page' : undefined" @click="go(item.id)">
      <span class="drawing">
        <component :is="item.icon" :size="22" :stroke-width="item.id === now ? 2.25 : 2" aria-hidden="true" />
        <Transition name="pop"><span v-if="item.count" class="count" aria-hidden="true">{{ item.count > 99 ? '99+' : item.count }}</span></Transition>
      </span>
      <span class="cut word">{{ item.label }}</span>
    </button>
  </nav>
</template>

<style scoped>
.dock {
  position: fixed;
  z-index: 5;
  left: 50%;
  bottom: calc(0.75rem + env(safe-area-inset-bottom));
  display: flex;
  width: min(27rem, calc(100% - 1rem));
  padding: 0.375rem;
  border: 1px solid var(--line);
  border-radius: 1.75rem;
  background: color-mix(in srgb, var(--card) 86%, transparent);
  -webkit-backdrop-filter: blur(20px) saturate(1.4);
  backdrop-filter: blur(20px) saturate(1.4);
  box-shadow: var(--shade);
  transform: translateX(-50%);
  transition: transform 0.42s var(--ease), opacity 0.25s;
  view-transition-name: dock;
}
.hidden {
  transform: translate(-50%, calc(100% + 2rem));
  opacity: 0;
}
.mark {
  position: absolute;
  inset-block: 0.375rem;
  inset-inline-start: 0.375rem;
  transition: transform 0.45s var(--spring);
}
.mark span {
  display: block;
  height: 100%;
  border-radius: 1.375rem;
  background: var(--raised);
}
.to {
  position: relative;
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 0.1875rem;
  padding: 0.5rem 0.0625rem;
  color: var(--soft);
  font-size: 0.75rem;
  line-height: 1.2;
  transition: color 0.25s;
}
.word {
  max-width: 100%;
  letter-spacing: -0.01em;
}
@media (max-width: 380px) {
  .word {
    font-size: 0.65rem;
  }
}
.drawing {
  position: relative;
  transition: transform 0.4s var(--spring), color 0.25s;
}
.to:active .drawing {
  transform: scale(0.82);
  transition-duration: 0.08s;
}
.now {
  color: var(--strong);
  font-weight: 500;
}
.now .drawing {
  color: var(--brand);
  transform: translateY(-1px) scale(1.08);
}
.count {
  position: absolute;
  top: -0.375rem;
  inset-inline-start: 0.9rem;
  min-width: 1.0625rem;
  padding: 0 0.25rem;
  border-radius: 1rem;
  background: var(--brand);
  color: var(--on-brand);
  font-size: 0.6875rem;
  font-weight: 600;
  line-height: 1.0625rem;
  text-align: center;
}
.pop-enter-active,
.pop-leave-active {
  transition: transform 0.35s var(--spring), opacity 0.2s;
}
.pop-enter-from,
.pop-leave-to {
  opacity: 0;
  transform: scale(0.3);
}
</style>
