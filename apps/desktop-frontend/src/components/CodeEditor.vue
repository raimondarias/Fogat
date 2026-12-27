<script setup lang="ts">
import {
  ChevronDownIcon,
  ChevronRightIcon,
  ChevronUpIcon,
  ClipboardPasteIcon,
  CopyIcon,
  Redo2Icon,
  ScissorsIcon,
  SearchIcon,
  SpinnerIcon,
  TextSelectIcon,
  Undo2Icon,
  XIcon,
} from '@orbiont/assets';
import type { Ace } from 'ace-builds';
import { nextTick, onBeforeUnmount, onMounted, ref, shallowRef, watch } from 'vue';

import { errorMessage, readClipboard } from '../api';
import { toast } from '../composables/feedback';
import { run } from '../composables/servers';
import { system } from '../composables/shell';
import { t } from '../i18n';
import ContextMenu, { type ContextItem } from './ContextMenu.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

/** Text editor with colours, find and replace. Adapted from Orbiont's FileEditor.vue. */
const props = defineProps<{ path: string; readonly?: boolean }>();
const text = defineModel<string>({ required: true });
const emit = defineEmits<{ save: [] }>();

const root = ref<HTMLElement | null>(null);
const holder = ref<HTMLElement | null>(null);
const editor = shallowRef<Ace.Editor | null>(null);
let gone = false;

const finding = ref(false);
const replacing = ref(false);
const needle = ref('');
const replacement = ref('');
const matches = ref(0);
const match = ref(0);

function count() {
  matches.value = needle.value
    ? (editor.value?.getValue() ?? '').toLowerCase().split(needle.value.toLowerCase()).length - 1
    : 0;
}

function search() {
  count();
  match.value = matches.value ? 1 : 0;
  if (!editor.value || !needle.value) return editor.value?.selection.clearSelection();
  editor.value.find(needle.value, { wrap: true, caseSensitive: false, regExp: false, start: undefined });
}

function step(by: 1 | -1) {
  if (!editor.value || !matches.value) return;
  if (by > 0) editor.value.findNext();
  else editor.value.findPrevious();
  match.value = ((match.value - 1 + by + matches.value) % matches.value) + 1;
}

function replace(all: boolean) {
  if (!editor.value || props.readonly || !matches.value) return;
  if (all) editor.value.replaceAll(replacement.value);
  else editor.value.replace(replacement.value);
  count();
  match.value = Math.min(match.value, matches.value);
}

async function openFind(withReplace = false) {
  const selected = editor.value?.getSelectedText() ?? '';
  finding.value = true;
  replacing.value ||= withReplace;
  if (selected && !selected.includes('\n')) needle.value = selected;
  await nextTick();
  root.value?.querySelector<HTMLInputElement>('.find input')?.select();
}

function closeFind() {
  finding.value = false;
  replacing.value = false;
  needle.value = '';
  editor.value?.focus();
}

const menuAt = ref<{ x: number; y: number } | null>(null);
const menuGroups = shallowRef<ContextItem[][]>([]);
const mac = system === 'macOS';
const keys = (letter: string) => (mac ? `⌘${letter}` : `Ctrl+${letter}`);

async function copy(cut: boolean) {
  const current = editor.value;
  if (!current) return;
  try {
    await navigator.clipboard.writeText(current.getCopyText());
    if (cut) current.execCommand('cut');
  } catch {
    toast('error', t('common.copyFailed'));
  }
}

const paste = () =>
  run(async () => {
    const clipboard = await readClipboard();
    if (clipboard) editor.value?.execCommand('paste', { text: clipboard });
  });

function openMenu(x: number, y: number) {
  const current = editor.value;
  if (!current) return;
  const locked = Boolean(props.readonly);
  const selected = Boolean(current.getCopyText());
  const history = current.session.getUndoManager();
  menuGroups.value = [
    [
      { label: t('files.undo'), icon: Undo2Icon, shortcut: keys('Z'), disabled: locked || !history.canUndo(), action: () => current.undo() },
      { label: t('files.redo'), icon: Redo2Icon, shortcut: mac ? '⇧⌘Z' : 'Ctrl+Y', disabled: locked || !history.canRedo(), action: () => current.redo() },
    ],
    [
      { label: t('files.cut'), icon: ScissorsIcon, shortcut: keys('X'), disabled: locked || !selected, action: () => copy(true) },
      { label: t('common.copy'), icon: CopyIcon, shortcut: keys('C'), disabled: !selected, action: () => copy(false) },
      { label: t('files.paste'), icon: ClipboardPasteIcon, shortcut: keys('V'), disabled: locked, action: paste },
      { label: t('files.selectAll'), icon: TextSelectIcon, shortcut: keys('A'), action: () => current.selectAll() },
    ],
    [{ label: t('files.search'), icon: SearchIcon, shortcut: keys('F'), action: () => openFind() }],
  ];
  menuAt.value = { x, y };
}

function closeMenu(dismissed: boolean) {
  menuAt.value = null;
  if (!dismissed) return editor.value?.focus();
  // A click outside may be going to another field: only take back a lost focus.
  setTimeout(() => {
    if (menuAt.value) return; // Another right click opened it again.
    const active = document.activeElement;
    if (!active || active === document.body || active.closest('[role="menu"]')) editor.value?.focus();
  });
}

const isMenuClick = (event: MouseEvent) => event.button === 2 || (mac && event.button === 0 && event.ctrlKey);

/** Ace would move the cursor and show the system's menu. */
function holdMenuClick(event: MouseEvent) {
  if (!isMenuClick(event)) return;
  event.preventDefault();
  event.stopPropagation();
}

function onContextMenu(event: MouseEvent) {
  const current = editor.value;
  if (!current) return;
  event.preventDefault();
  event.stopPropagation();
  const { row, column } = current.renderer.screenToTextCoordinates(event.clientX, event.clientY);
  const range = current.getSelectionRange();
  if (range.isEmpty() || !range.contains(row, column)) current.selection.moveToPosition({ row, column });
  current.focus();
  openMenu(event.clientX, event.clientY);
}

/** Shift+F10 and the menu key open it next to the cursor. */
function onMenuKey(event: KeyboardEvent) {
  const current = editor.value;
  if (!current || !(event.key === 'ContextMenu' || (event.shiftKey && event.key === 'F10'))) return;
  event.preventDefault();
  event.stopPropagation();
  current.renderer.scrollCursorIntoView();
  // Once drawn: a scroll that arrives late would close the menu.
  requestAnimationFrame(() =>
    requestAnimationFrame(() => {
      const { row, column } = current.getCursorPosition();
      const { pageX, pageY } = current.renderer.textToScreenCoordinates(row, column);
      openMenu(pageX, pageY + current.renderer.lineHeight);
    }),
  );
}

watch(needle, search);
watch(text, (value) => {
  // Only when it comes from outside: writing must not move the cursor.
  if (editor.value && editor.value.getValue() !== value) editor.value.setValue(value, -1);
});
watch(
  () => props.readonly,
  (value) => editor.value?.setReadOnly(Boolean(value)),
);

let sizes: ResizeObserver | undefined;
onMounted(async () => {
  try {
    const { createEditor } = await import('../ace');
    if (gone || !holder.value) return;
    const created = await createEditor(holder.value, props.path, text.value);
    if (gone) return created.destroy();
    created.setReadOnly(Boolean(props.readonly));
    created.on('change', () => (text.value = created.getValue()));
    created.commands.addCommand({ name: 'save', bindKey: { win: 'Ctrl-S', mac: 'Command-S|Ctrl-S' }, exec: () => emit('save') });
    created.commands.addCommand({ name: 'find', bindKey: { win: 'Ctrl-F', mac: 'Command-F' }, exec: () => void openFind(), readOnly: true });
    created.commands.addCommand({ name: 'replace', bindKey: { win: 'Ctrl-H', mac: 'Command-Option-F' }, exec: () => void openFind(true) });
    created.textInput.getElement().setAttribute('aria-label', props.path);
    created.renderer.scroller.setAttribute('aria-label', t('files.editorLabel', { name: props.path }));
    created.renderer.scroller.setAttribute('aria-roledescription', t('files.editorRole'));
    // Not typed: Ace labels its line numbers in English.
    const { $gutter } = created.renderer as unknown as { $gutter: HTMLElement };
    $gutter.setAttribute('aria-label', t('files.editorLines'));
    $gutter.removeAttribute('aria-roledescription');
    editor.value = created;
    sizes = new ResizeObserver(() => created.resize());
    sizes.observe(holder.value);
  } catch (error) {
    toast('error', errorMessage(error));
  }
});
onBeforeUnmount(() => {
  gone = true;
  sizes?.disconnect();
  editor.value?.destroy();
});

defineExpose({ openFind });
</script>

<template>
  <div ref="root" class="relative flex min-h-80 flex-1 flex-col overflow-hidden rounded-[20px] border border-solid border-surface-5 bg-[--code-bg]">
    <Transition name="page">
      <div
        v-if="finding"
        class="find absolute end-4 top-3 z-10 flex flex-col gap-1.5 rounded-2xl border border-solid border-surface-5 bg-surface-3 p-1.5 shadow-2xl"
        role="search"
        :aria-label="t('files.find')"
        @keydown.escape.stop="closeFind"
      >
        <div class="flex items-center gap-1">
          <button type="button" class="icon-button" :disabled="readonly" :aria-label="t('files.replace')" :title="t('files.replace')" :aria-expanded="replacing" @click="replacing = !replacing">
            <ChevronRightIcon class="size-icon-sm flip transition-transform" :class="replacing ? 'rotate-90 rtl:-rotate-90' : ''" aria-hidden="true" />
          </button>
          <Input
            v-model="needle"
            size="small"
            wrapper-class="w-44"
            autocomplete="off"
            :spellcheck="false"
            :aria-label="t('files.find')"
            :placeholder="t('files.find')"
            @keydown.enter.exact.prevent="step(1)"
            @keydown.shift.enter.prevent="step(-1)"
          />
          <span class="min-w-20 px-1 text-sm tabular-nums text-secondary" aria-live="polite">
            {{ needle ? (matches ? t('files.matches', { current: match, total: matches }) : t('files.noMatches')) : '' }}
          </span>
          <button type="button" class="icon-button" :disabled="!matches" :aria-label="t('files.previous')" :title="t('files.previous')" @click="step(-1)">
            <ChevronUpIcon class="size-icon-sm" aria-hidden="true" />
          </button>
          <button type="button" class="icon-button" :disabled="!matches" :aria-label="t('files.next')" :title="t('files.next')" @click="step(1)">
            <ChevronDownIcon class="size-icon-sm" aria-hidden="true" />
          </button>
          <button type="button" class="icon-button" :aria-label="t('common.close')" :title="t('common.close')" @click="closeFind">
            <XIcon class="size-icon-sm" aria-hidden="true" />
          </button>
        </div>
        <div v-if="replacing" class="flex items-center gap-1.5 ps-8">
          <Input
            v-model="replacement"
            size="small"
            wrapper-class="w-44"
            autocomplete="off"
            :spellcheck="false"
            :aria-label="t('files.replaceWith')"
            :placeholder="t('files.replaceWith')"
            @keydown.enter.prevent="replace(false)"
          />
          <Button size="sm" :disabled="!matches" @click="replace(false)">{{ t('files.replace') }}</Button>
          <Button size="sm" :disabled="!matches" @click="replace(true)">{{ t('files.replaceAll') }}</Button>
        </div>
      </div>
    </Transition>
    <SpinnerIcon v-if="!editor" class="absolute inset-0 m-auto size-[36px] animate-spin text-secondary" aria-hidden="true" />
    <div
      ref="holder"
      class="min-h-0 flex-1"
      @mousedown.capture="holdMenuClick"
      @mouseup.capture="holdMenuClick"
      @contextmenu.capture="onContextMenu"
      @keydown.capture="onMenuKey"
    />
    <ContextMenu :label="t('files.menu')" :at="menuAt" :groups="menuGroups" @close="closeMenu" />
  </div>
</template>
