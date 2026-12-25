<script setup lang="ts">
import { Archive, LoaderCircle, Plus, RotateCcw } from 'lucide-vue-next';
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
  <div class="page stack arrive">
    <button v-if="can('admin')" type="button" class="button main wide" :disabled="working !== null || server.busy || link.phase !== 'online'" @click="create">
      <LoaderCircle v-if="working === 'new'" class="spin" :size="20" aria-hidden="true" /><Plus v-else :size="20" aria-hidden="true" />
      {{ working === 'new' ? t('backups.creating') : t('backups.create') }}
    </button>
    <p v-if="failed" class="card">{{ failed }}</p>
    <template v-else-if="!backups">
      <span class="sr" role="status">{{ t('common.loading') }}</span>
      <div v-for="n in 3" :key="n" class="ghost" style="height: 4.25rem" />
    </template>
    <p v-else-if="!backups.length" class="card soft">{{ t('backups.empty') }}</p>
    <template v-else>
      <p v-if="can('admin') && server.running" class="soft small">{{ t('backups.stopFirst') }}</p>
      <TransitionGroup tag="ul" name="copy" class="stack copies">
        <li v-for="b in backups" :key="b.fileName" class="card row copy">
          <span class="what" aria-hidden="true"><Archive :size="20" /></span>
          <span class="grow">
            <span class="date">{{ formatDate(b.createdAt) }}</span><br />
            <span class="soft small">{{ formatSize(b.sizeBytes) }} · {{ b.kind === 'manual' ? t('backups.manual') : t('backups.automatic') }}</span>
          </span>
          <button
            v-if="can('admin')"
            type="button"
            class="button back"
            :disabled="server.running || server.busy || working !== null || link.phase !== 'online'"
            :aria-label="`${t('backups.restore')}: ${formatDate(b.createdAt)}`"
            @click="restore(b)"
          >
            <LoaderCircle v-if="working === b.fileName" :size="20" class="spin" aria-hidden="true" /><RotateCcw v-else :size="20" aria-hidden="true" />
          </button>
        </li>
      </TransitionGroup>
    </template>
  </div>
</template>

<style scoped>
.date {
  color: var(--strong);
  font-weight: 500;
}
.copies {
  gap: 0.625rem;
}
.copy {
  padding: 0.75rem;
}
.what {
  display: grid;
  place-items: center;
  width: 2.75rem;
  height: 2.75rem;
  border-radius: 0.875rem;
  background: var(--raised);
  color: var(--brand);
}
.back {
  width: 2.75rem;
  min-height: 2.75rem;
  padding: 0;
  border-radius: 50%;
}
.copy-enter-active,
.copy-leave-active,
.copy-move {
  transition: transform 0.4s var(--ease), opacity 0.25s;
}
.copy-enter-from,
.copy-leave-to {
  opacity: 0;
  transform: translateY(-14px) scale(0.96);
}
</style>
