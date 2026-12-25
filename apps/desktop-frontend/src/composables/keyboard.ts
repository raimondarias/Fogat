const MOVES = ['Tab', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight', 'Home', 'End'];
const writes = (target: EventTarget | null) =>
  target instanceof HTMLElement && target.matches('input:not([type=checkbox], [type=radio]), textarea, [contenteditable]');

/** Says in the page whether it is being used with the keyboard: only then is
 * the focus drawn. Arrows inside a text are for writing, not for moving. */
export function watchKeyboard(): void {
  const { dataset } = document.documentElement;
  const onKey = (event: KeyboardEvent) => {
    if (MOVES.includes(event.key) && (event.key === 'Tab' || !writes(event.target))) dataset.keyboard = '';
  };
  window.addEventListener('keydown', onKey, true);
  window.addEventListener('pointerdown', () => delete dataset.keyboard, true);
}
