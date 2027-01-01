<script setup lang="ts">
import { ChevronRight, EllipsisVertical, FileText, Folder as FolderIcon, Lock, Pencil, Plus, Trash2 } from 'lucide-vue-next';
import { computed, ref, watch } from 'vue';

import PickFiles from '../../components/PickFiles.vue';
import Sheet from '../../components/Sheet.vue';
import { confirm, run } from '../../feedback';
import { inside, native } from '../../here';
import { formatDate, formatSmallSize, s, t } from '../../i18n';
import { ask, link, mustStop, type FileEntry, type Folder, type Server } from '../../link';
import { openFile, openFolder } from '../../route';
import { useAnswer } from './load';
import StopFirst from './StopFirst.vue';
import TrashSheet, { type TrashItem } from './TrashSheet.vue';
import Waiting from './Waiting.vue';

const props = defineProps<{ server: Server; folder: string }>();
const { data, failed, load } = useAnswer<Folder>(() => ({ do: 'files', server: props.server.id, folder: props.folder }));
// Starting and stopping writes files.
watch([() => props.server.running, () => props.server.busy], () => void load());

/** The one of a PC is seen in the PC. */
const trash = ref<TrashItem[]>([]);
const inTrash = ref(false);
async function loadTrash() {
  if (inside.value && !props.folder) trash.value = await native<TrashItem[]>('list_trash', { serverId: props.server.id }).catch(() => []);
}
void loadTrash();
async function again() {
  await Promise.all([load(), loadTrash()]);
}

const parts = computed(() => (props.folder ? props.folder.split('/') : []));
const pathOf = (name: string) => (props.folder ? `${props.folder}/${name}` : name);
/** Each folder was one step in the history. */
const up = (levels: number) => history.go(-levels);

const filter = ref('');
const shown = computed(() => {
  const all = data.value?.entries ?? [];
  const text = all.length > 8 ? filter.value.trim().toLowerCase() : '';
  return all.filter((one) => one.name.toLowerCase().includes(text));
});
const onlyPc = (one: FileEntry) => !one.isDir && one.reach === 'name';
const renamable = (one: FileEntry) => inside.value || (!one.isDir && one.reach === 'write');
function open(one: FileEntry) {
  if (one.isDir) openFolder(pathOf(one.name));
  else if (!onlyPc(one)) openFile(pathOf(one.name));
}

const working = ref(false);
const offline = computed(() => link.phase !== 'online' || working.value);
const locked = computed(() => mustStop(props.server) || props.server.busy || offline.value);

const chosen = ref<FileEntry | null>(null);
const renaming = ref(false);
const newName = ref('');
function menu(one: FileEntry) {
  [chosen.value, renaming.value, newName.value] = [one, false, one.name];
}
async function rename() {
  const one = chosen.value;
  const name = newName.value.trim();
  if (!one || !name || name === one.name) return;
  working.value = true;
  if (await run(() => ask({ do: 'renameFile', server: props.server.id, path: pathOf(one.name), name }))) chosen.value = null;
  await load();
  working.value = false;
}
async function remove(one: FileEntry) {
  chosen.value = null;
  const { name } = one;
  const yes = await confirm({ title: s('files.deleteTitle', { name }), text: t('files.trash'), yes: s('files.delete'), danger: true });
  if (!yes) return;
  working.value = true;
  await run(() => ask({ do: 'deleteFile', server: props.server.id, path: pathOf(name) }), s('files.deleted', { name }));
  await again();
  working.value = false;
}

const upload = (paths: string[]) => native('upload_files', { serverId: props.server.id, folder: props.folder, paths }).finally(again);
const adding = ref(false);
const isFolder = ref(false);
const added = ref('');
function add() {
  [adding.value, isFolder.value, added.value] = [true, false, ''];
}
async function create() {
  const name = added.value.trim();
  if (!name) return;
  const folder = isFolder.value;
  working.value = true;
  const made = await run(() => ask({ do: 'createFile', server: props.server.id, folder: props.folder, name, isFolder: folder }));
  working.value = false;
  if (!made) return;
  adding.value = false;
  if (folder) await load();
  else openFile(pathOf(name));
}
</script>

<template>
  <div class="stack">
    <nav :aria-label="s('files.path')">
      <ol class="crumbs">
        <li>
          <button type="button" class="crumb" :aria-current="parts.length ? undefined : 'page'" :disabled="!parts.length" @click="up(parts.length)">{{ s('files.root') }}</button>
        </li>
        <li v-for="(part, i) in parts" :key="i">
          <ChevronRight :size="16" class="soft flip" aria-hidden="true" />
          <button type="button" class="crumb" :aria-current="i === parts.length - 1 ? 'page' : undefined" :disabled="i === parts.length - 1" @click="up(parts.length - 1 - i)">{{ part }}</button>
        </li>
      </ol>
    </nav>
    <Waiting v-if="!data" :failed="failed" @retry="load" />
    <template v-else>
      <button type="button" class="button main wide" :disabled="offline" @click="add"><Plus :size="20" aria-hidden="true" />{{ s('files.new') }}</button>
      <PickFiles v-if="inside" :label="s('files.upload')" :disabled="locked" :use="upload" :done="(count) => s(`files.uploaded.${count === 1 ? 'one' : 'other'}`, { count })" />
      <button v-if="inside && !folder && trash.length" type="button" class="button wide" @click="inTrash = true"><Trash2 :size="20" aria-hidden="true" />{{ s('trash.title') }} ({{ trash.length }})</button>
      <input v-if="data.entries.length > 8" v-model="filter" class="field" type="search" autocomplete="off" autocapitalize="none" autocorrect="off" spellcheck="false" :aria-label="s('files.search')" :placeholder="s('files.search')" />
      <p v-if="data.total > data.entries.length" class="card small">{{ t('files.more', { shown: data.entries.length, total: data.total }) }}</p>
      <p v-if="!data.entries.length" class="soft">{{ s('files.empty') }}</p>
      <p v-else-if="!shown.length" class="soft">{{ s('files.noFound') }}</p>
      <ul v-else class="list">
        <li v-for="one in shown" :key="one.name" class="file-row">
          <component :is="onlyPc(one) ? 'div' : 'button'" type="button" class="item row grow" :class="{ shut: onlyPc(one) }" @click="open(one)">
            <FolderIcon v-if="one.isDir" :size="20" class="brand" aria-hidden="true" />
            <Lock v-else-if="onlyPc(one)" :size="20" aria-hidden="true" />
            <FileText v-else :size="20" class="soft" aria-hidden="true" />
            <span class="grow">
              <span class="name" dir="auto">{{ one.name }}</span>
              <span class="soft small line">
                <template v-if="!one.isDir">{{ formatSmallSize(one.sizeBytes) }}<template v-if="one.modified"> · </template></template>
                <template v-if="one.modified">{{ formatDate(one.modified) }}</template>
              </span>
              <span v-if="onlyPc(one)" class="sr">{{ t('files.onlyPc') }}</span>
            </span>
            <ChevronRight v-if="one.isDir" :size="18" class="soft flip" aria-hidden="true" />
          </component>
          <button v-if="renamable(one) || one.removable" type="button" class="icon" :aria-label="s('files.actions', { name: one.name })" @click="menu(one)"><EllipsisVertical :size="20" aria-hidden="true" /></button>
        </li>
      </ul>
    </template>

    <Transition name="sheet" appear><TrashSheet v-if="inTrash" :server="server" :items="trash" @changed="again" @close="inTrash = false" /></Transition>
    <Transition name="sheet" appear>
      <Sheet v-if="adding" :title="s('files.new')" @close="adding = false">
        <form class="stack" @submit.prevent="create">
          <div class="segments" role="group">
            <button type="button" :aria-pressed="!isFolder" @click="isFolder = false">{{ s('files.newFile') }}</button>
            <button type="button" :aria-pressed="isFolder" @click="isFolder = true">{{ s('files.newFolder') }}</button>
          </div>
          <input v-model="added" class="field" type="text" maxlength="100" autocomplete="off" autocapitalize="none" autocorrect="off" spellcheck="false" :aria-label="s('files.name')" :placeholder="s('files.name')" />
          <button type="submit" class="button main wide" :disabled="offline || !added.trim()">{{ s('files.create') }}</button>
        </form>
      </Sheet>
    </Transition>
    <Transition name="sheet" appear>
      <Sheet v-if="chosen" :title="chosen.name" @close="chosen = null">
        <StopFirst :server="server" :text="t('files.stopFirst')" />
        <form v-if="renaming" class="stack" @submit.prevent="rename">
          <input v-model="newName" class="field" type="text" maxlength="100" autocomplete="off" autocapitalize="none" autocorrect="off" spellcheck="false" :aria-label="s('files.name')" />
          <button type="submit" class="button main wide" :disabled="locked || !newName.trim() || newName.trim() === chosen.name">{{ s('files.rename') }}</button>
        </form>
        <ul v-else class="list">
          <li v-if="renamable(chosen)"><button type="button" class="item row" :disabled="locked" @click="renaming = true"><Pencil :size="20" aria-hidden="true" />{{ s('files.rename') }}</button></li>
          <li v-if="chosen.removable"><button type="button" class="item row wrong" :disabled="locked" @click="remove(chosen)"><Trash2 :size="20" aria-hidden="true" />{{ s('files.delete') }}</button></li>
        </ul>
      </Sheet>
    </Transition>
  </div>
</template>

<style scoped>
.crumbs {
  display: flex;
  flex-wrap: wrap;
  margin: 0;
  padding: 0;
  list-style: none;
}
.crumbs li {
  display: flex;
  align-items: center;
  min-width: 0;
}
.crumb {
  min-width: 2.75rem;
  min-height: 2.75rem;
  padding: 0 0.375rem;
  color: var(--soft);
  overflow-wrap: anywhere;
}
.crumb:disabled {
  color: var(--strong);
  font-weight: 600;
}
.file-row {
  display: flex;
  align-items: center;
  padding-inline-end: 0.25rem;
}
.brand {
  color: var(--brand);
}
.name {
  display: block;
  color: var(--strong);
  overflow-wrap: anywhere;
}
.line {
  display: block;
}
.shut,
.shut .name {
  color: var(--soft);
}
.wrong {
  color: var(--bad);
}
</style>
