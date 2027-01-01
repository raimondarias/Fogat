<script lang="ts">
export interface TrashItem {
  id: string;
  /** Where it was, from the folder of the server. */
  path: string;
  isDir: boolean;
  sizeBytes: number;
  /** Seconds since 1970. */
  deletedAt: number;
}
</script>

<script setup lang="ts">
import { FileText, Folder as FolderIcon, History, Trash2 } from 'lucide-vue-next';
import { computed, ref } from 'vue';

import Sheet from '../../components/Sheet.vue';
import { confirm, run, toast } from '../../feedback';
import { native } from '../../here';
import { formatDate, formatSmallSize, s } from '../../i18n';
import type { Server } from '../../link';

/** What was deleted in a server of this phone and can still come back. */
const props = defineProps<{ server: Server; items: TrashItem[] }>();
const emit = defineEmits<{ changed: []; close: [] }>();

const working = ref(false);
const locked = computed(() => working.value || props.server.busy);
const days = ref(0);
void native<{ trashDays: number }>('get_settings').then(
  (settings) => (days.value = settings.trashDays),
  () => undefined,
);

const nameOf = (item: TrashItem) => item.path.split('/').at(-1) ?? item.path;
const folderOf = (item: TrashItem) => item.path.split('/').slice(0, -1).join('/') || s('files.root');
const dayOf = (date: Date) => new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();
/** Counted in calendar days, as "tomorrow" is. */
function left(item: TrashItem): string {
  const end = new Date((item.deletedAt + days.value * 86_400) * 1000);
  const count = Math.round((dayOf(end) - dayOf(new Date())) / 86_400_000);
  return count > 0 ? s(`trash.left.${count === 1 ? 'one' : 'other'}`, { count }) : s('trash.leftToday');
}

async function change(action: () => Promise<unknown>) {
  working.value = true;
  await run(action);
  working.value = false;
  // Also when it failed: part of it may be done.
  emit('changed');
}
const restore = (item: TrashItem) =>
  change(async () => {
    const path = await native<string>('restore_trash', { serverId: props.server.id, id: item.id });
    toast('good', path === item.path ? s('trash.restored', { name: nameOf(item) }) : s('trash.restoredAs', { path }));
  });
async function erase(items: TrashItem[], title: string) {
  const ids = items.map((item) => item.id);
  if (await confirm({ title, text: s('trash.deleteText'), yes: s('trash.delete'), danger: true })) await change(() => native('delete_trash', { serverId: props.server.id, ids }));
}
</script>

<template>
  <Sheet :title="s('trash.title')" @close="emit('close')">
    <p v-if="!items.length" class="soft">{{ s('trash.empty') }}</p>
    <template v-else>
      <ul class="list raised">
        <li v-for="item in items" :key="item.id" class="thing">
          <component :is="item.isDir ? FolderIcon : FileText" :size="20" class="soft" aria-hidden="true" />
          <span class="grow">
            <span class="name" dir="auto">{{ nameOf(item) }}</span>
            <span class="soft small line"><bdi>{{ folderOf(item) }}</bdi> · {{ formatSmallSize(item.sizeBytes) }}</span>
            <span class="soft small line">{{ [formatDate(item.deletedAt * 1000), days ? left(item) : ''].filter(Boolean).join(' · ') }}</span>
          </span>
          <button type="button" class="icon" :disabled="locked" :aria-label="`${s('trash.restore')}: ${nameOf(item)}`" @click="restore(item)"><History :size="20" aria-hidden="true" /></button>
          <button type="button" class="icon wrong" :disabled="locked" :aria-label="`${s('trash.delete')}: ${nameOf(item)}`" @click="erase([item], s('trash.deleteTitle', { name: nameOf(item) }))"><Trash2 :size="20" aria-hidden="true" /></button>
        </li>
      </ul>
      <button type="button" class="button danger wide" :disabled="locked" @click="erase(items, s('trash.emptyTitle'))"><Trash2 :size="20" aria-hidden="true" />{{ s('trash.emptyIt') }}</button>
    </template>
  </Sheet>
</template>

<style scoped>
.thing {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  padding: 0.5rem 0.25rem 0.5rem 1rem;
}
.thing + .thing {
  border-top: 1px solid var(--line);
}
.name {
  color: var(--strong);
  overflow-wrap: anywhere;
}
.name,
.line {
  display: block;
}
.wrong {
  color: var(--bad);
}
</style>
