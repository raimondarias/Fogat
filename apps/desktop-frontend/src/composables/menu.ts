import { nextTick, ref } from 'vue';

import { usePopup } from './popup';

/** List of actions that opens from a button and is used with the arrow keys. */
export function useMenu(options: Parameters<typeof usePopup>[2] = {}) {
  const root = ref<HTMLElement | null>(null);
  const panel = ref<HTMLElement | null>(null);
  const { open, style } = usePopup(root, panel, options);

  const items = () => [...(panel.value?.querySelectorAll<HTMLElement>('[role^="menuitem"]:not(:disabled)') ?? [])];

  async function toggle() {
    open.value = !open.value;
    if (!open.value) return;
    await nextTick();
    const list = items();
    (list.find((item) => item.getAttribute('aria-checked') === 'true') ?? list[0])?.focus({ preventScroll: true });
  }
  function close() {
    open.value = false;
    root.value?.querySelector('button')?.focus();
  }
  function onKeydown(event: KeyboardEvent) {
    const list = items();
    const at = list.indexOf(document.activeElement as HTMLElement);
    const to = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: -1 }[event.key];
    if (to !== undefined) {
      event.preventDefault();
      list.at(to % list.length)?.focus();
    } else if (event.key === 'Escape' || event.key === 'Tab') {
      event.preventDefault();
      event.stopPropagation();
      close();
    }
  }
  return { root, panel, open, style, toggle, close, onKeydown };
}
