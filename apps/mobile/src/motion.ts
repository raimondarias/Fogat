import { nextTick, onUnmounted, ref } from 'vue';

import { rtl } from './i18n';

const less = matchMedia('(prefers-reduced-motion: reduce)');
/** Whether the phone asks for as little movement as possible. */
export const calm = () => less.matches;

/** A tap that is felt, on the phones that can. */
export const buzz = (ms = 8) => void navigator.vibrate?.(ms);

/** Changes the page turning what is in both (a server's card) from one into the other. */
export function morph(change: () => void) {
  if (calm() || !document.startViewTransition) return change();
  document.startViewTransition(async () => {
    change();
    await nextTick();
  });
}

/** Whether the keyboard is taking up part of the screen. */
export function useKeyboard() {
  const up = ref(false);
  const view = window.visualViewport;
  let [width, tallest] = [0, 0];
  const look = () => {
    if (!view) return;
    // Turning the phone also changes the height.
    if (view.width !== width) [width, tallest] = [view.width, 0];
    tallest = Math.max(tallest, view.height);
    up.value = view.height < tallest - 140;
  };
  look();
  view?.addEventListener('resize', look);
  onUnmounted(() => view?.removeEventListener('resize', look));
  return up;
}

/** Sliding a finger sideways: `move` while it goes, `end` with where it went. */
export function sideways(on: { move: (dx: number) => void; end: (way: -1 | 0 | 1) => void }) {
  let from: { x: number; y: number; at: number } | null = null;
  let sure = false;
  let dx = 0;
  const finish = (way: -1 | 0 | 1) => {
    if (sure) on.end(way);
    [from, sure, dx] = [null, false, 0];
  };
  return {
    touchstart(event: TouchEvent) {
      const touch = event.touches[0];
      // The edges belong to the phone's own gesture to go back.
      const edge = !touch || touch.clientX < 28 || touch.clientX > innerWidth - 28;
      const busy = (event.target as Element).closest('input, select, textarea, dialog');
      from = event.touches.length === 1 && touch && !edge && !busy ? { x: touch.clientX, y: touch.clientY, at: event.timeStamp } : null;
    },
    touchmove(event: TouchEvent) {
      const touch = event.touches[0];
      if (!from || !touch) return;
      dx = touch.clientX - from.x;
      const dy = Math.abs(touch.clientY - from.y);
      if (!sure) {
        if (dy > 10 && dy > Math.abs(dx)) from = null;
        else if (Math.abs(dx) > 12 && Math.abs(dx) > dy * 1.6) sure = true;
      }
      if (sure) on.move(dx);
    },
    touchend(event: TouchEvent) {
      if (!from) return finish(0);
      const fast = Math.abs(dx) / Math.max(event.timeStamp - from.at, 1) > 0.45;
      finish(sure && (Math.abs(dx) > innerWidth * 0.28 || (fast && Math.abs(dx) > 36)) ? (dx < 0 !== rtl.value ? 1 : -1) : 0);
    },
    touchcancel: () => finish(0),
  };
}
