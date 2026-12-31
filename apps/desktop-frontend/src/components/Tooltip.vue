<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue';

/**
 * Shows every `title` of the app with Orbiont's look instead of the system's.
 * While it is shown the attribute is put aside, so there are not two.
 */
type Side = 'top' | 'bottom' | 'left' | 'right';
const GAP = 10;
const EDGE = 8;

const shown = ref<{ text: string; side: Side; style: Record<string, string> } | null>(null);
const panel = ref<HTMLElement | null>(null);
let owner: HTMLElement | null = null;
let text = '';
let timer: ReturnType<typeof setTimeout> | undefined;

// Its text can change while it is shown, and the element can go away.
const changes = new MutationObserver(() => {
  if (!owner?.isConnected) return leave();
  const next = owner.getAttribute('title');
  if (!next) return;
  text = next;
  owner.removeAttribute('title');
  if (shown.value) place();
});

function place() {
  if (!owner) return;
  const box = owner.getBoundingClientRect();
  const rtl = document.documentElement.dir === 'rtl';
  const beside = owner.closest('[data-tips="beside"]') !== null;
  const side: Side = beside ? (rtl ? 'left' : 'right') : box.top > 56 ? 'top' : 'bottom';
  shown.value = { text, side, style: { visibility: 'hidden' } };
  requestAnimationFrame(() => {
    const own = panel.value;
    if (!own || !shown.value) return;
    const { offsetWidth: width, offsetHeight: height } = own;
    const middle = box.left + box.width / 2;
    const left = beside
      ? rtl ? box.left - GAP - width : box.right + GAP
      : Math.min(Math.max(middle - width / 2, EDGE), window.innerWidth - width - EDGE);
    const top = beside
      ? Math.min(Math.max(box.top + (box.height - height) / 2, EDGE), window.innerHeight - height - EDGE)
      : side === 'top' ? box.top - GAP - height : box.bottom + GAP;
    shown.value.style = {
      left: `${left}px`,
      top: `${top}px`,
      '--arrow': `${beside ? box.top + box.height / 2 - top : middle - left}px`,
    };
  });
}

function enter(element: HTMLElement, wait: number) {
  if (element === owner) return;
  leave();
  text = element.getAttribute('title') ?? '';
  if (!text.trim()) return;
  owner = element;
  element.removeAttribute('title');
  changes.observe(element, { attributeFilter: ['title'] });
  timer = setTimeout(place, wait);
}

function leave() {
  clearTimeout(timer);
  changes.disconnect();
  if (owner && !owner.hasAttribute('title')) owner.setAttribute('title', text);
  owner = null;
  shown.value = null;
}

const over = (event: Event) => {
  const target = event.target instanceof Element ? event.target : null;
  if (owner && target && owner.contains(target) && !target.closest('[title]')) return;
  const element = target?.closest<HTMLElement>('[title]');
  if (element) enter(element, shown.value ? 0 : 150);
  else leave();
};
/** With the keyboard, what is focused also says what it is. */
const focus = (event: Event) => {
  if ('keyboard' in document.documentElement.dataset) over(event);
};
const key = (event: KeyboardEvent) => event.key === 'Escape' && leave();

const LISTENERS: [string, (event: never) => void][] = [
  ['pointerover', over],
  ['focusin', focus],
  ['focusout', leave],
  ['pointerdown', leave],
  ['keydown', key],
  ['scroll', leave],
];
onMounted(() => {
  for (const [name, listener] of LISTENERS) document.addEventListener(name, listener as EventListener, { capture: true, passive: true });
  document.documentElement.addEventListener('pointerleave', leave);
  window.addEventListener('blur', leave);
});
onBeforeUnmount(() => {
  leave();
  for (const [name, listener] of LISTENERS) document.removeEventListener(name, listener as EventListener, { capture: true });
  document.documentElement.removeEventListener('pointerleave', leave);
  window.removeEventListener('blur', leave);
});
</script>

<template>
  <Teleport to="body">
    <Transition name="tip">
      <div v-if="shown" ref="panel" class="tip" role="tooltip" :data-side="shown.side" :style="shown.style" dir="auto">
        {{ shown.text }}
      </div>
    </Transition>
  </Teleport>
</template>

<style scoped>
.tip {
  position: fixed;
  z-index: 60;
  max-width: 20rem;
  border: 1px solid var(--surface-5);
  border-radius: 0.5rem;
  background: var(--surface-3);
  padding: 0.625rem 0.75rem;
  color: var(--color-text-primary);
  font-size: 0.9rem;
  font-weight: 500;
  line-height: 1.2;
  overflow-wrap: anywhere;
  pointer-events: none;
  filter: drop-shadow(0 2px 0.4rem rgb(0 0 0 / 0.5));
}
.tip::after {
  position: absolute;
  width: 0.625rem;
  height: 0.625rem;
  border: solid var(--surface-5);
  border-width: 0 1px 1px 0;
  background: inherit;
  content: '';
}
.tip[data-side='top']::after {
  bottom: calc(-0.3125rem - 1px);
  left: calc(var(--arrow, 50%) - 0.3125rem);
  transform: rotate(45deg);
}
.tip[data-side='bottom']::after {
  top: calc(-0.3125rem - 1px);
  left: calc(var(--arrow, 50%) - 0.3125rem);
  transform: rotate(225deg);
}
.tip[data-side='right']::after {
  top: calc(var(--arrow, 50%) - 0.3125rem);
  left: calc(-0.3125rem - 1px);
  transform: rotate(135deg);
}
.tip[data-side='left']::after {
  top: calc(var(--arrow, 50%) - 0.3125rem);
  right: calc(-0.3125rem - 1px);
  transform: rotate(-45deg);
}
.tip-enter-active {
  transition:
    transform 0.125s ease-in-out,
    opacity 0.125s ease-in-out;
}
.tip-leave-active {
  transition: opacity 0.0625s;
}
.tip-enter-from {
  opacity: 0;
  transform: scale(0.85);
}
.tip-leave-to {
  opacity: 0;
}
</style>
