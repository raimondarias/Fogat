<script setup lang="ts">
import { LoaderCircle, Plus } from 'lucide-vue-next';
import { onMounted, onUnmounted, ref, watch } from 'vue';

import { confirm, run } from '../feedback';
import { formatDate, formatSize, problem, t } from '../i18n';
import { ask, can, link, onWelcome, type Backup, type Server } from '../link';

const props = defineProps<{ server: Server }>();
const backups = ref<Backup[] | null>(null);
const failed = ref('');
const working = ref<string | null>(null);

async function load() {
  failed.value = '';
  try {
    backups.value = (await ask({ do: 'backups', server: props.server.id })) as Backup[];
  } catch (error) {
    failed.value = problem(error);
  }
}
onMounted(load);
onUnmounted(onWelcome(() => void load()));
// It may have been made from the PC.
watch(() => props.server.busy, (busy) => busy || void load());

async function create() {
  working.value = 'new';
  await run(() => ask({ do: 'createBackup', server: props.server.id }), t('backups.created'));
  working.value = null;
}
async function restore(backup: Backup) {
  const yes = await confirm({
    title: t('backups.restoreTitle'),
    text: t('backups.restoreText', { date: formatDate(backup.createdAt) }),
    yes: t('backups.restore'),
    danger: true,
  });
  if (!yes) return;
  working.value = backup.fileName;
  await run(() => ask({ do: 'restoreBackup', server: props.server.id, file: backup.fileName }), t('backups.restored'));
  working.value = null;
}
</script>

<template>
  <div class="page stack">
    <button v-if="can('admin')" type="button" class="button main wide" :disabled="working !== null || server.busy || link.phase !== 'online'" @click="create">
      <LoaderCircle v-if="working === 'new'" class="spin" :size="20" aria-hidden="true" /><Plus v-else :size="20" aria-hidden="true" />
      {{ working === 'new' ? t('backups.creating') : t('backups.create') }}
    </button>
    <p v-if="failed" class="card">{{ failed }}</p>
    <p v-else-if="!backups" class="row soft"><LoaderCircle class="spin" :size="20" aria-hidden="true" /> {{ t('common.loading') }}</p>
    <p v-else-if="!backups.length" class="card soft">{{ t('backups.empty') }}</p>
    <template v-else>
      <p v-if="can('admin') && server.running" class="soft small">{{ t('backups.stopFirst') }}</p>
      <ul class="list">
        <li v-for="b in backups" :key="b.fileName" class="item row">
          <span class="grow">
            <span class="date">{{ formatDate(b.createdAt) }}</span><br />
            <span class="soft small">{{ formatSize(b.sizeBytes) }} · {{ b.kind === 'manual' ? t('backups.manual') : t('backups.automatic') }}</span>
          </span>
          <button
            v-if="can('admin')"
            type="button"
            class="button"
            :disabled="server.running || server.busy || working !== null || link.phase !== 'online'"
            :aria-label="`${t('backups.restore')}: ${formatDate(b.createdAt)}`"
            @click="restore(b)"
          >
            {{ working === b.fileName ? t('backups.restoring') : t('backups.restore') }}
          </button>
        </li>
      </ul>
    </template>
  </div>
</template>

<style scoped>
.date {
  color: var(--strong);
}
</style>
