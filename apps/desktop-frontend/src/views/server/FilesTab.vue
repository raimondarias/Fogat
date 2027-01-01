<script setup lang="ts">
import {
  ChevronDownIcon,
  ChevronRightIcon,
  ChevronUpIcon,
  ContractIcon,
  CopyIcon,
  ExpandIcon,
  FileCogIcon,
  FileIcon,
  FileTextIcon,
  FolderIcon,
  GlobeIcon,
  HomeIcon,
  MoreHorizontalIcon,
  PackageClosedIcon,
  PencilIcon,
  PlusIcon,
  SearchIcon,
  TrashIcon,
  UploadIcon,
} from '@orbiont/assets';
import type { UnlistenFn } from '@tauri-apps/api/event';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import { open } from '@tauri-apps/plugin-dialog';
import { computed, onMounted, onUnmounted, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';

import * as api from '../../api';
import type { FileEntry } from '../../api';
import CodeEditor from '../../components/CodeEditor.vue';
import FloatingBar from '../../components/FloatingBar.vue';
import MenuButton, { type MenuItem } from '../../components/MenuButton.vue';
import SaveBar from '../../components/SaveBar.vue';
import Notice from '../../components/Notice.vue';
import TrashWindow from '../../components/TrashWindow.vue';
import { ask, confirm, guardUnsaved } from '../../composables/feedback';
import { useWide } from '../../composables/popup';
import { runChange } from '../../composables/restart';
import { copyText, run, useServer } from '../../composables/servers';
import { settingsSection } from '../../composables/settingsWindow';
import { isFar } from '../../farCalls';
import { formatDate, formatSize, t, tn } from '../../i18n';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

const props = defineProps<{ serverId: number }>();
const route = useRoute();
const router = useRouter();
const { state } = useServer(() => props.serverId);
/** In another device: no trash to see nor files of this PC to send. */
const far = computed(() => isFar(props.serverId));
const readonly = computed(() => opened.value?.editable === false);

const TEXT = /\.(txt|ya?ml|toml|json5?|properties|conf|cfg|ini|log|md|sk|js|zs|mcmeta|mcfunction|sh|bat|csv|xml|html|css|lang)$/i;
const entries = ref<FileEntry[]>([]);
const loading = ref(true);
const working = ref(false);
const locked = computed(() => working.value || Boolean(state.value?.busy));

const trash = ref<api.TrashItem[]>([]);
const showingTrash = ref(false);
const trashDays = ref(3);
async function loadTrashDays() {
  if (far.value) return;
  try {
    trashDays.value = (await api.getSettings()).trashDays;
  } catch {
    // Only informative.
  }
}
// The days are changed in a window over this page.
watch(settingsSection, (section) => section || void loadTrashDays());
const loadTrash = async () =>
  far.value ||
  run(async () => {
    trash.value = await api.listTrash(props.serverId);
  });

// Both live in the address, so "back" works and other pages can link here.
const folder = computed(() => String(route.query.folder ?? ''));
const filePath = computed(() => String(route.query.file ?? ''));
const shownPath = computed(() => filePath.value || folder.value);
const crumbs = computed(() => {
  const parts = shownPath.value.split('/').filter(Boolean);
  return parts.map((name, i) => ({ name, path: parts.slice(0, i + 1).join('/') }));
});

const opened = ref<api.TextFile | null>(null);
const text = ref('');
const dirty = computed(() => opened.value !== null && text.value !== opened.value.text);
const { canLeave } = guardUnsaved(() => dirty.value);

const canChange = computed(() => !locked.value);
/** What a server that is on keeps writing: changing it can damage a world. */
const inWorld = computed(() => /^worlds?([/_]|$)|(^|\/)(region|entities|poi|playerdata|db)(\/|$)/i.test(shownPath.value));
const editor = ref<InstanceType<typeof CodeEditor> | null>(null);
const wide = useWide();

// List: search, order and selection
type Column = 'name' | 'sizeBytes' | 'modified';
const query = ref('');
const order = ref<{ by: Column; down: boolean }>({ by: 'name', down: false });
const selected = ref<string[]>([]);
const columns = computed(() => [
  { id: 'name' as const, label: t('files.name'), class: 'min-w-0 flex-1' },
  { id: 'sizeBytes' as const, label: t('files.size'), class: 'w-24' },
  { id: 'modified' as const, label: t('files.modified'), class: 'w-36 max-lg:!hidden' },
]);
const listed = computed(() => {
  const { by, down } = order.value;
  const words = query.value.trim().toLowerCase();
  return entries.value
    .filter((entry) => entry.name.toLowerCase().includes(words))
    .sort((a, b) => {
      // Folders always go first, whatever the order.
      if (a.isDir !== b.isDir) return a.isDir ? -1 : 1;
      const names = a.name.localeCompare(b.name, undefined, { numeric: true });
      const result = by === 'name' ? names : (a[by] ?? 0) - (b[by] ?? 0) || names;
      return down ? -result : result;
    });
});
const allSelected = computed(
  () => listed.value.length > 0 && listed.value.every((entry) => selected.value.includes(entry.name)),
);
const sortBy = (by: Column) =>
  (order.value = { by, down: order.value.by === by ? !order.value.down : by !== 'name' });
const toggleAll = () => (selected.value = allSelected.value ? [] : listed.value.map((entry) => entry.name));

function iconOf(entry: FileEntry) {
  if (entry.isDir) {
    if (/^(mods|plugins)$/.test(entry.name)) return PackageClosedIcon;
    return /^world/.test(entry.name) ? GlobeIcon : FolderIcon;
  }
  if (/\.(ya?ml|toml|json5?|properties|conf|cfg|ini)$/i.test(entry.name)) return FileCogIcon;
  if (/\.jar$/i.test(entry.name)) return PackageClosedIcon;
  return TEXT.test(entry.name) ? FileTextIcon : FileIcon;
}

const newItems = computed<MenuItem[]>(() => [
  { label: t('files.newFile'), icon: FileTextIcon, action: () => create(false) },
  { label: t('files.newFolder'), icon: FolderIcon, action: () => create(true) },
  ...(far.value
    ? []
    : [
        { label: t('files.upload'), icon: UploadIcon, disabled: !canChange.value, action: () => upload(false) },
        { label: t('files.uploadFolder'), icon: UploadIcon, disabled: !canChange.value, action: () => upload(true) },
      ]),
]);
const entryItems = (entry: FileEntry): MenuItem[] => [
  { label: t('files.copyPath'), icon: CopyIcon, action: () => copyText(far.value ? child(entry.name) : `${state.value?.dirPath}/${child(entry.name)}`) },
  { label: t('files.rename'), icon: PencilIcon, disabled: !canChange.value, action: () => rename(entry) },
  { label: t('files.delete'), icon: TrashIcon, danger: true, disabled: !canChange.value, action: () => remove([entry.name]) },
];

const child = (name: string) => (folder.value ? `${folder.value}/${name}` : name);
const go = (query: { folder?: string; file?: string }) =>
  router.push({ query: { tab: 'files', ...query } });

async function load() {
  if (route.query.tab !== 'files') return;
  loading.value = true;
  const path = shownPath.value;
  selected.value = [];
  const done = await run(async () => {
    if (filePath.value) {
      const file = await api.readFile(props.serverId, filePath.value);
      if (path !== shownPath.value) return;
      opened.value = file;
      text.value = file.text;
    } else {
      opened.value = null;
      const list = await api.listFiles(props.serverId, folder.value);
      if (path === shownPath.value) entries.value = list;
    }
  });
  if (!filePath.value) await loadTrash();
  loading.value = false;
  // Not a text file, or it is gone: back to where it is.
  if (!done && path) await router.replace({ query: { tab: 'files', folder: path.split('/').slice(0, -1).join('/') || undefined } });
}

async function change(action: () => Promise<unknown>, success?: string) {
  working.value = true;
  const done = await runChange(props.serverId, action, success);
  working.value = false;
  if (done) await load();
}

function openEntry(entry: FileEntry) {
  if (entry.isDir) void go({ folder: child(entry.name) });
  else void go({ file: child(entry.name) });
}

async function create(isDir: boolean) {
  const name = await ask({
    title: isDir ? t('files.newFolder') : t('files.newFile'),
    label: t('files.name'),
    value: isDir ? '' : '.txt',
    confirmLabel: t('files.create'),
  });
  if (name) await change(() => api.createFile(props.serverId, folder.value, name, isDir));
}

async function rename(entry: FileEntry) {
  const name = await ask({
    title: t('files.renameTitle', { name: entry.name }),
    label: t('files.name'),
    value: entry.name,
    confirmLabel: t('files.rename'),
  });
  if (name && name !== entry.name) {
    await change(() => api.renameFile(props.serverId, child(entry.name), name));
  }
}

async function remove(names: string[]) {
  const [first] = names;
  if (first === undefined) return;
  const one = names.length === 1;
  const { confirmed } = await confirm({
    title: one ? t('files.deleteTitle', { name: first }) : t('files.deleteMany', { count: names.length }),
    text: [
      far.value ? '' : trashDays.value ? tn('files.deleteTextDays', trashDays.value) : t('files.deleteTextForever'),
      state.value?.running ? t('files.inUse') : '',
    ].filter(Boolean).join(' '),
    confirmLabel: t('files.delete'),
    danger: true,
  });
  if (!confirmed) return;
  working.value = true;
  await runChange(props.serverId, async () => {
    for (const name of names) await api.deleteFile(props.serverId, child(name));
  }, one ? t('files.deleted', { name: first }) : t('files.deletedMany', { count: names.length }));
  working.value = false;
  // Also when one failed: the others are already gone.
  await load();
}

async function upload(directory: boolean) {
  const picked = await open({ multiple: true, directory, title: t('files.upload') });
  await addPaths(typeof picked === 'string' ? [picked] : (picked ?? []));
}

async function addPaths(paths: string[]) {
  if (!paths.length) return;
  await change(
    () => api.uploadFiles(props.serverId, folder.value, paths),
    tn('files.uploaded', paths.length),
  );
}

async function save() {
  const file = opened.value;
  if (!file || !dirty.value) return;
  working.value = true;
  await runChange(props.serverId, async () => {
    opened.value = await api.writeFile(props.serverId, filePath.value, text.value, file.revision);
  }, t('settings.saved'));
  working.value = false;
}

async function closeFile() {
  if (!(await canLeave())) return;
  opened.value = null;
  await go({ folder: filePath.value.split('/').slice(0, -1).join('/') || undefined });
}

// Files dropped from the desktop
const dropping = ref(false);
let unlisten: UnlistenFn | undefined;
let unmounted = false;
async function listenDrops() {
  const stop = await getCurrentWebview().onDragDropEvent(({ payload }) => {
    const accepts = !far.value && canChange.value && !filePath.value;
    dropping.value = accepts && (payload.type === 'enter' || payload.type === 'over');
    if (accepts && payload.type === 'drop') void addPaths(payload.paths);
  });
  if (unmounted) stop();
  else unlisten = stop;
}
onUnmounted(() => {
  unmounted = true;
  unlisten?.();
});

watch(shownPath, () => {
  query.value = '';
  wide.value = false;
});
watch(shownPath, load);
onMounted(() => {
  void load();
  void loadTrashDays();
  void run(listenDrops);
});
</script>

<template>
  <div class="flex min-h-0 flex-1 flex-col" :class="wide ? 'fixed inset-0 z-30 bg-surface-1 p-6' : ''">
    <div class="flex flex-wrap items-center gap-x-4 gap-y-3">
      <nav class="flex min-w-48 flex-1 flex-wrap items-center" :aria-label="t('files.path')">
        <Button icon-only class="me-2" :aria-label="t('files.root')" :title="t('files.root')" @click="go({})">
          <HomeIcon class="size-icon-sm" aria-hidden="true" />
        </Button>
        <template v-for="(crumb, index) in crumbs" :key="crumb.path">
          <ChevronRightIcon v-if="index" class="flip size-icon-sm shrink-0 text-secondary" aria-hidden="true" />
          <span v-if="index === crumbs.length - 1" class="break-all px-2 font-semibold text-contrast" aria-current="page" dir="auto">
            {{ crumb.name }}
          </span>
          <button v-else type="button" class="crumb" @click="go({ folder: crumb.path })" dir="auto">{{ crumb.name }}</button>
        </template>
      </nav>
      <div v-if="opened" class="flex items-center gap-1">
        <Button icon-only :aria-label="t('files.find')" :title="t('files.find')" @click="editor?.openFind()">
          <SearchIcon class="size-icon-sm" aria-hidden="true" />
        </Button>
        <Button icon-only :aria-label="wide ? t('common.shrink') : t('common.expand')" :title="wide ? t('common.shrink') : t('common.expand')" @click="wide = !wide">
          <component :is="wide ? ContractIcon : ExpandIcon" class="size-icon-sm" aria-hidden="true" />
        </Button>
        <Button class="ms-1" @click="closeFile">{{ t('common.close') }}</Button>
      </div>
      <div v-else-if="!filePath" class="flex items-center gap-2">
        <Input v-model="query" type="search" clearable :clear-label="t('common.clear')" :icon="SearchIcon" wrapper-class="w-56" :aria-label="t('files.search')" :placeholder="t('common.search')" />
        <Button v-if="!far" @click="showingTrash = true">
          <TrashIcon aria-hidden="true" /> {{ t('trash.title') }}
          <span v-if="trash.length" class="rounded-md bg-surface-5 px-1.5 text-xs font-semibold tabular-nums">{{ trash.length }}</span>
        </Button>
        <MenuButton :label="t('files.new')" :items="newItems" :disabled="locked">
          <PlusIcon aria-hidden="true" /> {{ t('files.new') }} <ChevronDownIcon aria-hidden="true" />
        </MenuButton>
      </div>
    </div>

    <Notice v-if="state?.running && inWorld" kind="warning" class="mt-4">{{ t('files.worldInUse') }}</Notice>
    <template v-if="opened && filePath">
      <CodeEditor :key="filePath" ref="editor" v-model="text" :path="filePath" :readonly="working || readonly" class="mt-4" @save="save" />
      <p class="field-hint">{{ t('files.editorHint') }}</p>
      <SaveBar :shown="dirty" :saving="working" :disabled="locked" @save="save" @reset="text = opened.text" />
    </template>

    <template v-else>
      <p v-if="loading && !entries.length" class="text-secondary">{{ t('common.loading') }}</p>
      <div v-else class="table mt-4" :class="{ 'is-dropping': dropping }">
        <div class="table-head">
          <input
            type="checkbox"
            class="check"
            :checked="allSelected"
            :indeterminate.prop="selected.length > 0 && !allSelected"
            :disabled="!canChange || !listed.length"
            :aria-label="t('files.selectAll')"
            @change="toggleAll"
          />
          <button
            v-for="column in columns"
            :key="column.id"
            type="button"
            class="sort"
            :class="[column.class, order.by === column.id ? 'text-contrast' : 'text-secondary']"
            :aria-label="t('files.sortBy', { column: column.label })"
            :aria-pressed="order.by === column.id"
            @click="sortBy(column.id)"
          >
            {{ column.label }}
            <component :is="order.down ? ChevronDownIcon : ChevronUpIcon" v-if="order.by === column.id" class="size-icon-sm" aria-hidden="true" />
          </button>
          <span class="w-8" />
        </div>
        <p v-if="!listed.length" class="m-0 px-4 py-6 text-center text-secondary">
          {{ dropping ? t('files.drop') : query ? t('files.noFound') : t('files.empty') }}
        </p>
        <ul v-else class="m-0 list-none p-0">
          <li
            v-for="entry in listed"
            :key="entry.name"
            class="file-row"
            :class="{ 'is-selected': selected.includes(entry.name) }"
            @click="openEntry(entry)"
          >
            <input
              v-model="selected"
              type="checkbox"
              class="check"
              :value="entry.name"
              :disabled="!canChange"
              :aria-label="t('files.select', { name: entry.name })"
              @click.stop
            />
            <button type="button" class="file-open" @click.stop="openEntry(entry)">
              <component :is="iconOf(entry)" class="size-icon-sm shrink-0" :class="entry.isDir ? 'text-orange' : 'text-secondary'" aria-hidden="true" />
              <span class="min-w-0 truncate" dir="auto">{{ entry.name }}</span>
            </button>
            <span class="w-24 shrink-0 text-sm text-secondary">{{ entry.isDir ? '—' : formatSize(entry.sizeBytes) }}</span>
            <span class="w-36 shrink-0 text-sm text-secondary max-lg:hidden">
              {{ entry.modified ? formatDate(new Date(entry.modified).toISOString()) : '—' }}
            </span>
            <span @click.stop>
              <MenuButton boxed :label="t('files.actions', { name: entry.name })" :items="entryItems(entry)">
                <MoreHorizontalIcon class="size-icon-sm" aria-hidden="true" />
              </MenuButton>
            </span>
          </li>
        </ul>
      </div>
      <p v-if="canChange && !far" class="field-hint">{{ t('files.dropHint') }}</p>
      <FloatingBar :shown="selected.length > 0" :label="tn('files.selected', selected.length)">
        <p class="m-0 min-w-32 flex-1 font-semibold text-contrast">{{ tn('files.selected', selected.length) }}</p>
        <Button type="quiet" @click="selected = []">{{ t('files.unselect') }}</Button>
        <Button type="colored" color="red" :loading="working" :disabled="!canChange" @click="remove(selected)">
          <TrashIcon aria-hidden="true" /> {{ t('files.delete') }}
        </Button>
      </FloatingBar>
    </template>
    <TrashWindow
      v-if="showingTrash"
      :server-id="serverId"
      :items="trash"
      :days="trashDays"
      @changed="load"
      @close="showingTrash = false"
    />
  </div>
</template>

<style scoped>
/* Table look adapted from Orbiont's file manager. */
.table {
  display: block;
  overflow: hidden;
  border: 1px solid var(--surface-5);
  border-radius: 20px;
  transition: border-color 0.12s;
}
.is-dropping {
  border-color: var(--color-brand);
  box-shadow: 0 0 0 1px var(--color-brand);
}
.table-head,
.file-row {
  display: flex;
  align-items: center;
  gap: 0.75rem;
  padding: 0 0.75rem 0 1rem;
}
.table-head {
  height: 3rem;
  background: var(--surface-3);
}
.file-row {
  min-height: 3rem;
  border-top: 1px solid var(--surface-4);
  background: var(--surface-2);
  cursor: pointer;
  transition: background-color 0.1s;
}
.file-row:nth-child(even) {
  background: color-mix(in srgb, var(--surface-2) 55%, var(--surface-1));
}
.file-row:hover {
  background: var(--surface-4);
}
.file-row.is-selected {
  background: var(--color-brand-highlight);
}
.sort {
  display: flex;
  align-items: center;
  gap: 0.25rem;
  border: 0;
  border-radius: 0.375rem;
  background: transparent;
  padding: 0;
  font: inherit;
  font-weight: 510;
  text-align: start;
  cursor: pointer;
}
.sort:hover {
  color: var(--color-text-primary);
}
.file-open {
  display: flex;
  min-width: 0;
  flex: 1;
  align-items: center;
  gap: 0.75rem;
  align-self: stretch;
  border: 0;
  border-radius: 0.5rem;
  background: transparent;
  padding: 0;
  color: var(--color-text-primary);
  font: inherit;
  font-weight: 450;
  text-align: start;
  cursor: pointer;
}
.crumb {
  border: 0;
  border-radius: 0.5rem;
  background: transparent;
  padding: 0.25rem 0.5rem;
  color: var(--color-text-tertiary);
  font: inherit;
  font-weight: 510;
  word-break: break-all;
  cursor: pointer;
}
.crumb:hover {
  color: var(--color-text-primary);
}
</style>
