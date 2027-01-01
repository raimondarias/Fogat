<script setup lang="ts">
import { Archive, CalendarClock, EllipsisVertical, LoaderCircle, Lock, LockOpen, Plus, RotateCcw, Trash2 } from 'lucide-vue-next';
import { onMounted, onUnmounted, ref, watch } from 'vue';

import Sheet from '../components/Sheet.vue';
import { confirm, run } from '../feedback';
import { inside } from '../here';
import { formatDate, formatSize, problem, s, t } from '../i18n';
import { ask, may, mustStop, link, onWelcome, type Backup, type Server } from '../link';

import { openPage, openTab } from '../route';
import { pagesOf } from './manage/titles';

const props = defineProps<{ server: Server }>();
const backups = ref<Backup[] | null>(null);
const failed = ref('');
const working = ref<string | null>(null);
const chosen = ref<Backup | null>(null);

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

/** Here none is made by itself: whoever wants them often leaves it as a task. */
async function plan() {
  await openTab('manage');
  openPage('tasks');
}

async function create() {
  working.value = 'new';
  await run(() => ask({ do: 'createBackup', server: props.server.id }), t('backups.created'));
  working.value = null;
}
async function restore(backup: Backup) {
  chosen.value = null;
  const yes = await confirm({
    title: t('backups.restoreTitle'),
    text: [
      inside.value ? s('backups.restoreText', { date: formatDate(backup.createdAt) }) : t(link.guest ? 'guest.restoreText' : 'backups.restoreText', { date: formatDate(backup.createdAt) }),
      props.server.running ? s('running.restarts') : '',
    ].filter(Boolean).join(' '),
    yes: t('backups.restore'),
    danger: true,
  });
  if (!yes) return;
  working.value = backup.fileName;
  await run(() => ask({ do: 'restoreBackup', server: props.server.id, file: backup.fileName }), t('backups.restored'));
  working.value = null;
}
async function lock(backup: Backup) {
  chosen.value = null;
  working.value = backup.fileName;
  await run(() => ask({ do: 'lockBackup', server: props.server.id, file: backup.fileName, locked: !backup.locked }));
  await load();
  working.value = null;
}
async function remove(backup: Backup) {
  chosen.value = null;
  const yes = await confirm({
    title: t('backups.deleteTitle'),
    text: t('backups.deleteText', { date: formatDate(backup.createdAt) }),
    yes: t('backups.delete'),
    danger: true,
  });
  if (!yes) return;
  working.value = backup.fileName;
  await run(() => ask({ do: 'deleteBackup', server: props.server.id, file: backup.fileName }), t('backups.deleted'));
  await load();
  working.value = null;
}
</script>

<template>
  <div class="page stack arrive">
    <button v-if="may(server.id, 'backups')" type="button" class="button main wide" :disabled="working !== null || server.busy || link.phase !== 'online'" @click="create">
      <LoaderCircle v-if="working === 'new'" class="spin" :size="20" aria-hidden="true" /><Plus v-else :size="20" aria-hidden="true" />
      {{ working === 'new' ? t('backups.creating') : t('backups.create') }}
    </button>
    <button v-if="pagesOf(server).includes('tasks')" type="button" class="button wide" @click="plan"><CalendarClock :size="20" aria-hidden="true" />{{ t('backups.plan') }}</button>
    <p v-if="failed" class="card">{{ failed }}</p>
    <template v-else-if="!backups">
      <span class="sr" role="status">{{ t('common.loading') }}</span>
      <div v-for="n in 3" :key="n" class="ghost" style="height: 4.25rem" />
    </template>
    <p v-else-if="!backups.length" class="card soft">{{ t('backups.empty') }}</p>
    <template v-else>
      <p v-if="may(server.id, 'backups') && mustStop(server)" class="soft small">{{ t('backups.stopFirst') }}</p>
      <TransitionGroup tag="ul" name="copy" class="stack copies">
        <li v-for="b in backups" :key="b.fileName" class="card row copy">
          <span class="what" aria-hidden="true"><Archive :size="20" /></span>
          <span class="grow">
            <span class="date">{{ formatDate(b.createdAt) }}</span><br />
            <span class="soft small">{{ formatSize(b.sizeBytes) }} · {{ b.kind === 'manual' ? t('backups.manual') : t('backups.automatic') }}<template v-if="b.locked"> · {{ t('backups.locked') }}</template></span>
          </span>
          <button
            v-if="may(server.id, 'backups')"
            type="button"
            class="button back"
            :disabled="working !== null || link.phase !== 'online'"
            :aria-label="`${t('backups.options')}: ${formatDate(b.createdAt)}`"
            @click="chosen = b"
          >
            <LoaderCircle v-if="working === b.fileName" :size="20" class="spin" aria-hidden="true" /><EllipsisVertical v-else :size="20" aria-hidden="true" />
          </button>
        </li>
      </TransitionGroup>
    </template>
    <Transition name="sheet" appear>
      <Sheet v-if="chosen" :title="formatDate(chosen.createdAt)" @close="chosen = null">
        <p v-if="mustStop(server)" class="soft small">{{ t('backups.stopFirst') }}</p>
        <ul class="list">
          <li><button type="button" class="item row" :disabled="mustStop(server) || server.busy" @click="restore(chosen)"><RotateCcw :size="20" aria-hidden="true" />{{ t('backups.restore') }}</button></li>
          <template v-if="link.features">
            <li><button type="button" class="item row" :disabled="server.busy" @click="lock(chosen)"><component :is="chosen.locked ? LockOpen : Lock" :size="20" aria-hidden="true" />{{ t(chosen.locked ? 'backups.unlock' : 'backups.lock') }}</button></li>
            <li v-if="!chosen.locked"><button type="button" class="item row bad" :disabled="server.busy" @click="remove(chosen)"><Trash2 :size="20" aria-hidden="true" />{{ t('backups.delete') }}</button></li>
          </template>
        </ul>
      </Sheet>
    </Transition>
  </div>
</template>

<style scoped>
.date {
  color: var(--strong);
  font-weight: 500;
}
.bad {
  color: var(--bad);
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
