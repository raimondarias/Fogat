import { onBeforeUnmount, ref, watch, type Ref } from 'vue';

import { rtl } from '../i18n';

const GAP = 8;
const MARGIN = 8;

/** What the panel opens from: an element, or just a place in the window. */
export type PopupAnchor = Pick<HTMLElement, 'getBoundingClientRect' | 'contains'>;

/**
 * Places a panel next to its button, above everything else and inside the
 * window: it opens upwards when there is no room below.
 */
export function usePopup(
  anchor: Ref<PopupAnchor | null>,
  panel: Ref<HTMLElement | null>,
  options: {
    matchWidth?: boolean;
    alignEnd?: boolean;
    maxHeight?: number;
    gap?: number;
    /** It closed by itself: a click outside, a scroll or a resize. */
    onDismiss?: () => void;
  } = {},
) {
  const open = ref(false);
  const style = ref<Record<string, string>>({});

  function place() {
    const from = anchor.value?.getBoundingClientRect();
    if (!from || !panel.value) return;
    const limit = options.maxHeight ?? 300;
    const gap = options.gap ?? GAP;
    const height = Math.min(panel.value.scrollHeight + 2, limit);
    const below = window.innerHeight - from.bottom - gap - MARGIN;
    const above = from.top - gap - MARGIN;
    const up = below < height && above > below;
    const width = options.matchWidth ? from.width : panel.value.offsetWidth;
    // The start is on the right in Arabic.
    const toRight = Boolean(options.alignEnd) !== rtl.value;
    const left = toRight ? from.right - width : from.left;
    style.value = {
      left: `${Math.max(MARGIN, Math.min(left, window.innerWidth - width - MARGIN))}px`,
      ...(up ? { bottom: `${window.innerHeight - from.top + gap}px` } : { top: `${from.bottom + gap}px` }),
      ...(options.matchWidth ? { width: `${width}px` } : {}),
      maxHeight: `${Math.min(limit, up ? above : below)}px`,
      transformOrigin: `${options.alignEnd ? (toRight ? 'right' : 'left') : 'center'} ${up ? 'bottom' : 'top'}`,
    };
  }

  const inside = (target: EventTarget | null) =>
    target instanceof Node && (anchor.value?.contains(target) || panel.value?.contains(target));
  function dismiss() {
    open.value = false;
    options.onDismiss?.();
  }
  const onPointer = (event: Event) => {
    if (!inside(event.target)) dismiss();
  };
  // The page moved under it: following the button would look worse than closing.
  const onScroll = (event: Event) => {
    if (!(event.target instanceof Node && panel.value?.contains(event.target))) dismiss();
  };
  const onResize = () => dismiss();

  function listen(on: boolean) {
    const change = on ? 'addEventListener' : 'removeEventListener';
    document[change]('pointerdown', onPointer, true);
    document[change]('scroll', onScroll, true);
    window[change]('resize', onResize);
  }

  // After drawing it: its size decides where it goes.
  watch(
    open,
    (isOpen) => {
      listen(isOpen);
      if (isOpen) place();
    },
    { flush: 'post' },
  );
  onBeforeUnmount(() => listen(false));

  return { open, style };
}

/** A view that can fill the window; Escape goes back. */
export function useWide() {
  const wide = ref(false);
  // On the document: in Safari's engine a clicked button does not take the focus.
  const onKey = (event: KeyboardEvent) => {
    if (event.key === 'Escape' && !event.defaultPrevented) wide.value = false;
  };
  watch(wide, (on) => document[on ? 'addEventListener' : 'removeEventListener']('keydown', onKey as EventListener));
  onBeforeUnmount(() => document.removeEventListener('keydown', onKey));
  return wide;
}
