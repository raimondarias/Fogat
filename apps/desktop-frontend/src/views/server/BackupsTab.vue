<script setup lang="ts">
import { ArchiveIcon, HistoryIcon, LockIcon, LockOpenIcon, TrashIcon } from '@orbiont/assets';
import { computed, onMounted, ref, watch } from 'vue';

import * as api from '../../api';
import type { BackupInfo } from '../../api';
import StopFirst from '../../components/StopFirst.vue';
import { confirm } from '../../composables/feedback';
import { refreshServers, run, useServer } from '../../composables/servers';
import { openSettings, settingsSection } from '../../composables/settingsWindow';
import { runTask } from '../../composables/tasks';
import { formatDate, formatSize, t, tn, type TextKey } from '../../i18n';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

const props = defineProps<{ serverId: number }>();
const { state } = useServer(() => props.serverId);
const backups = ref<BackupInfo[]>([]);
const interval = ref(0);
const kept = ref(0);
const loading = ref(true);
const working = ref<string | null>(null);
const locked = computed(() => working.value !== null || Boolean(state.value?.busy));

const kindLabel = (kind: string) => t(`backups.kind.${kind}` as TextKey);

async function load() {
  await run(async () => {
    backups.value = await api.listBackups(props.serverId);
  });
  loading.value = false;
}

async function change(key: string, action: () => Promise<unknown>, success: string) {
  working.value = key;
  await runTask({ serverId: props.serverId, title: t('tabs.backups'), done: () => success }, action);
  working.value = null;
  await Promise.all([load(), refreshServers()]);
}

async function restore(backup: BackupInfo) {
  const { confirmed } = await confirm({
    title: t('backups.restoreTitle'),
    text: t('backups.restoreText', { date: formatDate(backup.createdAt, true) }),
    confirmLabel: t('backups.restore'),
  });
  if (confirmed) {
    await change(
      backup.fileName,
      () => api.restoreBackup(props.serverId, backup.fileName),
      t('backups.restored'),
    );
  }
}

async function remove(backup: BackupInfo) {
  const { confirmed } = await confirm({
    title: t('backups.deleteTitle'),
    text: t('backups.deleteText', { date: formatDate(backup.createdAt, true) }),
    confirmLabel: t('backups.delete'),
    danger: true,
  });
  if (confirmed) {
    await change(
      backup.fileName,
      () => api.deleteBackup(props.serverId, backup.fileName),
      t('backups.deleted'),
    );
  }
}

async function toggleLock(backup: BackupInfo) {
  working.value = backup.fileName;
  await run(() => api.lockBackup(props.serverId, backup.fileName, !backup.locked));
  await load();
  working.value = null;
}

/** The ones Fogat made by itself. */
const automatic = computed(() => backups.value.filter((backup) => backup.kind !== 'manual'));
/** Locked ones are never deleted. */
const clearable = computed(() => automatic.value.filter((backup) => !backup.locked));
const totalSize = computed(() => backups.value.reduce((sum, backup) => sum + backup.sizeBytes, 0));

async function removeAutomatic() {
  const names = clearable.value.map((backup) => backup.fileName);
  const { confirmed } = await confirm({
    title: tn('backups.clearTitle', names.length),
    text:
      clearable.value.length < automatic.value.length
        ? `${t('backups.clearText')} ${t('backups.clearLocked')}`
        : t('backups.clearText'),
    confirmLabel: t('backups.delete'),
    danger: true,
  });
  if (!confirmed) return;
  await change(
    'clear',
    async () => {
      for (const name of names) await api.deleteBackup(props.serverId, name);
    },
    t('backups.cleared'),
  );
}

// A scheduled backup may finish while this tab is open.
watch(
  () => state.value?.busy,
  (busy) => {
    if (!busy && !working.value) void load();
  },
);
async function loadLimits() {
  try {
    const settings = await api.getSettings();
    interval.value = settings.backupsIntervalHours;
    kept.value = settings.backupsKept;
  } catch {
    // Only informative.
  }
}
// The schedule is changed in a window over this page.
watch(settingsSection, (section) => section || void loadLimits());
onMounted(() => {
  void load();
  void loadLimits();
});
</script>

<template>
  <div class="flex flex-wrap items-center gap-x-4 gap-y-3">
    <p class="m-0 min-w-64 flex-1 leading-relaxed text-secondary">
      {{ interval > 0 ? t('backups.scheduleOn', { hours: interval }) : t('backups.scheduleOff') }}
      <template v-if="kept">{{ tn('backups.kept', kept) }}</template>
      <button type="button" class="link-button" @click="openSettings('backups')">{{ t('backups.changeSchedule') }}</button>
    </p>
    <Button
      type="colored"
      :loading="working === 'new'"
      :disabled="locked || (state?.running && !state.ready)"
      @click="change('new', () => api.createBackup(serverId), t('backups.created'))"
    >
      <ArchiveIcon aria-hidden="true" /> {{ working === 'new' ? t('backups.creating') : t('backups.create') }}
    </Button>
  </div>

  <StopFirst
    v-if="state?.running && backups.length"
    :server-id="serverId"
    :text="t('backups.stopFirst')"
    class="mt-5"
  />

  <p v-if="loading" class="text-secondary">{{ t('common.loading') }}</p>
  <div v-else-if="!backups.length" class="panel mt-5">
    <h2 class="panel-title">{{ t('backups.emptyTitle') }}</h2>
    <p class="m-0 mt-1 text-secondary">{{ t('backups.emptyText') }}</p>
  </div>
  <div v-if="backups.length" class="mt-5 flex flex-wrap items-center gap-3 text-sm text-secondary">
    <span class="flex-1">{{ tn('backups.total', backups.length) }} · {{ formatSize(totalSize) }}</span>
    <button v-if="automatic.length" type="button" class="link-button disabled:opacity-50" :disabled="locked || !clearable.length" @click="removeAutomatic">
      {{ t('backups.clear') }}
    </button>
  </div>
  <ul v-if="backups.length" class="panel m-0 mt-2 list-none !py-2">
    <li v-for="backup in backups" :key="backup.fileName" class="row">
      <span class="min-w-48 flex-1">
        <span class="block font-semibold text-contrast">{{ formatDate(backup.createdAt, true) }}</span>
        <span class="block text-sm text-secondary">
          {{ kindLabel(backup.kind) }} · {{ formatSize(backup.sizeBytes) }}
          <template v-if="backup.locked">
            · <LockIcon class="inline size-3.5 align-[-2px]" aria-hidden="true" /> {{ t('backups.locked') }}
          </template>
        </span>
      </span>
      <Button
        :loading="working === backup.fileName"
        :disabled="locked || state?.running"
        :aria-label="`${t('backups.restore')}: ${formatDate(backup.createdAt, true)}`"
        @click="restore(backup)"
      >
        <HistoryIcon aria-hidden="true" /> {{ t('backups.restore') }}
      </Button>
      <button
        type="button"
        class="icon-button disabled:opacity-50"
        :disabled="locked"
        :aria-pressed="backup.locked"
        :aria-label="`${t('backups.lock')}: ${formatDate(backup.createdAt, true)}`"
        :title="t(backup.locked ? 'backups.unlock' : 'backups.lock')"
        @click="toggleLock(backup)"
      >
        <component :is="backup.locked ? LockIcon : LockOpenIcon" class="size-icon-sm" :class="backup.locked ? 'text-orange' : ''" aria-hidden="true" />
      </button>
      <button
        type="button"
        class="icon-button disabled:opacity-50"
        :disabled="locked || backup.locked"
        :aria-label="`${t('backups.delete')}: ${formatDate(backup.createdAt, true)}`"
        :title="t(backup.locked ? 'backups.unlockFirst' : 'backups.delete')"
        @click="remove(backup)"
      >
        <TrashIcon class="size-icon-sm" aria-hidden="true" />
      </button>
    </li>
  </ul>
  <p v-if="backups.length" class="field-hint">{{ t('backups.lockHint') }}</p>
</template>
