<script setup lang="ts">
import { FileIcon, FolderIcon, HistoryIcon, TrashIcon } from '@orbiont/assets';
import { computed, ref } from 'vue';

import * as api from '../api';
import type { TrashItem } from '../api';
import { confirm, toast } from '../composables/feedback';
import { run, useServer } from '../composables/servers';
import { formatDate, formatSize, t, tn } from '../i18n';
import ModalWindow from './ModalWindow.vue';
import StopFirst from './StopFirst.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

/** What was deleted in the file manager and can still come back. */
const props = defineProps<{ serverId: number; items: TrashItem[]; days: number }>();
const emit = defineEmits<{ changed: []; close: [] }>();
const { state } = useServer(() => props.serverId);
const working = ref(false);
const locked = computed(() => working.value || Boolean(state.value?.busy));

const nameOf = (item: TrashItem) => item.path.split('/').at(-1) ?? item.path;
const folderOf = (item: TrashItem) => item.path.split('/').slice(0, -1).join('/') || t('files.root');
const dayOf = (date: Date) => new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();

/** Counted in calendar days, as "tomorrow" is. */
function left(item: TrashItem): string {
  const end = new Date((item.deletedAt + props.days * 86400) * 1000);
  const days = Math.round((dayOf(end) - dayOf(new Date())) / 86_400_000);
  return days > 0 ? tn('trash.left', days) : t('trash.leftToday');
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
    const path = await api.restoreTrash(props.serverId, item.id);
    toast(
      'success',
      path === item.path ? t('trash.restored', { name: nameOf(item) }) : t('trash.restoredAs', { path }),
    );
  });

async function erase(items: TrashItem[], title: string) {
  const ids = items.map((item) => item.id);
  const { confirmed } = await confirm({
    title,
    text: t('trash.deleteText'),
    confirmLabel: t('trash.delete'),
    danger: true,
  });
  if (confirmed) await change(() => api.deleteTrash(props.serverId, ids));
}
</script>

<template>
  <ModalWindow :title="t('trash.title')" @close="emit('close')">
    <div class="min-h-0 flex-1 overflow-y-auto px-6 py-4">
      <StopFirst v-if="state?.running && items.length" :server-id="serverId" :text="t('trash.stopFirst')" class="mb-3" />
      <p v-if="!items.length" class="m-0 py-6 text-center text-secondary">{{ t('trash.empty') }}</p>
      <ul v-else class="m-0 list-none p-0">
        <li v-for="item in items" :key="item.id" class="row">
          <component :is="item.isDir ? FolderIcon : FileIcon" class="size-icon-sm shrink-0" :class="item.isDir ? 'text-orange' : 'text-secondary'" aria-hidden="true" />
          <span class="min-w-48 flex-1">
            <span class="block break-all font-semibold text-contrast">{{ nameOf(item) }}</span>
            <span class="block break-all text-sm text-secondary">{{ folderOf(item) }} · {{ formatSize(item.sizeBytes) }}</span>
            <span class="block text-sm text-secondary">
              {{ formatDate(new Date(item.deletedAt * 1000).toISOString(), true) }}<template v-if="days"> · {{ left(item) }}</template>
            </span>
          </span>
          <Button :disabled="locked || state?.running" :aria-label="`${t('trash.restore')}: ${nameOf(item)}`" @click="restore(item)">
            <HistoryIcon aria-hidden="true" /> {{ t('trash.restore') }}
          </Button>
          <button
            type="button"
            class="icon-button disabled:opacity-50"
            :disabled="locked"
            :aria-label="`${t('trash.delete')}: ${nameOf(item)}`"
            :title="t('trash.delete')"
            @click="erase([item], t('trash.deleteTitle', { name: nameOf(item) }))"
          >
            <TrashIcon class="size-icon-sm" aria-hidden="true" />
          </button>
        </li>
      </ul>
    </div>
    <footer v-if="items.length" class="flex justify-end border-0 border-t border-solid border-surface-5 px-6 py-4">
      <Button type="outlined" color="red" :disabled="locked" @click="erase(items, t('trash.emptyTitle'))">
        <TrashIcon aria-hidden="true" /> {{ t('trash.emptyIt') }}
      </Button>
    </footer>
  </ModalWindow>
</template>
