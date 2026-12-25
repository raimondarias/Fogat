import { computed, onBeforeUnmount, onMounted, ref } from 'vue';

import { confirmRequest } from './feedback';

/** Windows open over the page, the last one on top. */
const stack = ref<symbol[]>([]);
/** The page under a window cannot be used meanwhile. */
export const modalOpen = computed(() => stack.value.length > 0);

/** Registers a window while it exists; Escape closes only the one on top. */
export function useModal(close: () => void) {
  const id = Symbol('modal');
  let focused: Element | null = null;
  const onKey = (event: KeyboardEvent) => {
    if (event.key !== 'Escape' || event.defaultPrevented || confirmRequest.value) return;
    if (stack.value.at(-1) !== id) return;
    event.preventDefault();
    close();
  };
  onMounted(() => {
    focused = document.activeElement;
    stack.value = [...stack.value, id];
    document.addEventListener('keydown', onKey);
  });
  onBeforeUnmount(() => {
    stack.value = stack.value.filter((other) => other !== id);
    document.removeEventListener('keydown', onKey);
    // Once the page can be used again.
    setTimeout(() => {
      if (focused instanceof HTMLElement && focused.isConnected) focused.focus({ preventScroll: true });
    });
  });
  const isTop = computed(() => stack.value.at(-1) === id);
  return { isTop };
}
