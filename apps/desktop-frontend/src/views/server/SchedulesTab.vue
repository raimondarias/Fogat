<script setup lang="ts">
import {
  ArchiveIcon,
  CalendarIcon,
  MessageIcon,
  PencilIcon,
  PlayIcon,
  PlusIcon,
  RefreshCwIcon,
  StopCircleIcon,
  TerminalSquareIcon,
  TrashIcon,
} from '@orbiont/assets';
import { onMounted, onUnmounted, ref } from 'vue';

import * as api from '../../api';
import type { Schedule, ScheduleAction, SchedulePlan } from '../../api';
import ScheduleWindow from '../../components/ScheduleWindow.vue';
import Toggle from '../../components/Toggle.vue';
import { confirm } from '../../composables/feedback';
import { refreshStates, run } from '../../composables/servers';
import { t } from '../../i18n';
import { ALL_DAYS, describeAction, describeWhen, formatMoment, nextRun } from '../../schedules';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

const props = defineProps<{ serverId: number }>();
const schedules = ref<Schedule[]>([]);
const loading = ref(true);
const working = ref<number | null>(null);
const editing = ref<{ id: number | null; plan: SchedulePlan } | null>(null);

const icons = {
  restart: RefreshCwIcon,
  start: PlayIcon,
  stop: StopCircleIcon,
  backup: ArchiveIcon,
  command: TerminalSquareIcon,
} satisfies Record<ScheduleAction, unknown>;

const daily = (): SchedulePlan => ({
  action: 'restart',
  when: { type: 'daily', minute: 300, days: [...ALL_DAYS] },
  command: '',
  warning: t('schedules.warningRestart'),
  enabled: true,
});
const every = (action: ScheduleAction, minutes: number, command = ''): SchedulePlan => ({
  action,
  when: { type: 'every', minutes },
  command,
  warning: '',
  enabled: true,
});
const ideas = [
  { label: 'schedules.idea.restart', icon: RefreshCwIcon, plan: daily },
  { label: 'schedules.idea.backup', icon: ArchiveIcon, plan: () => every('backup', 360) },
  { label: 'schedules.idea.message', icon: MessageIcon, plan: () => every('command', 60, t('schedules.ideaMessage')) },
] as const;

async function load() {
  try {
    schedules.value = await api.listSchedules(props.serverId);
  } catch {
    // The next round tries again.
  }
  loading.value = false;
}

async function setEnabled(schedule: Schedule, enabled: boolean) {
  await run(() => api.saveSchedule(props.serverId, schedule.id, { ...schedule.plan, enabled }));
  await load();
}

async function runNow(schedule: Schedule) {
  working.value = schedule.id;
  await run(() => api.runSchedule(schedule.id), t('schedules.ran'));
  working.value = null;
  await Promise.all([load(), refreshStates()]);
}

async function remove(schedule: Schedule) {
  const { confirmed } = await confirm({
    title: t('schedules.deleteTitle'),
    text: `${describeAction(schedule.plan)} · ${describeWhen(schedule.plan.when)}`,
    confirmLabel: t('schedules.delete'),
    danger: true,
  });
  if (confirmed) await run(() => api.deleteSchedule(schedule.id), t('schedules.deleted'));
  await load();
}

function onSaved() {
  editing.value = null;
  void load();
}

// They run by themselves: their dates change while this is open.
let timer: ReturnType<typeof setInterval> | undefined;
onMounted(() => {
  void load();
  timer = setInterval(() => void load(), 10_000);
});
onUnmounted(() => clearInterval(timer));
</script>

<template>
  <div class="flex items-center gap-4">
    <p class="m-0 min-w-0 flex-1 leading-relaxed text-secondary">{{ t('schedules.text') }}</p>
    <Button type="colored" @click="editing = { id: null, plan: daily() }">
      <PlusIcon aria-hidden="true" /> {{ t('schedules.new') }}
    </Button>
  </div>

  <p v-if="loading" class="text-secondary">{{ t('common.loading') }}</p>
  <div v-else-if="!schedules.length" class="panel mt-5 !p-8 text-center">
    <CalendarIcon class="mx-auto size-[48px] text-secondary" aria-hidden="true" />
    <h3 class="panel-title mt-3">{{ t('schedules.emptyTitle') }}</h3>
    <p class="m-0 mt-1 text-secondary">{{ t('schedules.emptyText') }}</p>
    <div class="mt-5 grid grid-cols-3 gap-3">
      <button v-for="idea in ideas" :key="idea.label" type="button" class="idea" @click="editing = { id: null, plan: idea.plan() }">
        <component :is="idea.icon" class="size-icon-sm shrink-0 text-brand" aria-hidden="true" />
        {{ t(idea.label) }}
      </button>
    </div>
  </div>
  <ul v-else class="panel m-0 mt-5 list-none !py-2">
    <li v-for="schedule in schedules" :key="schedule.id" class="row !flex-nowrap">
      <component
        :is="icons[schedule.plan.action]"
        class="size-icon-sm shrink-0"
        :class="schedule.plan.enabled ? 'text-brand' : 'text-secondary'"
        aria-hidden="true"
      />
      <span class="min-w-0 flex-1">
        <span class="block truncate font-semibold text-contrast" :class="schedule.plan.action === 'command' ? 'font-mono text-sm' : ''">
          {{ describeAction(schedule.plan) }}
        </span>
        <span class="block text-sm text-secondary">
          {{ describeWhen(schedule.plan.when) }} ·
          <template v-if="!schedule.plan.enabled">{{ t('schedules.off') }}</template>
          <template v-else>{{ t('schedules.next', { date: formatMoment(nextRun(schedule) ?? new Date()) }) }}</template>
          <template v-if="schedule.lastRun"> · {{ t('schedules.last', { date: formatMoment(new Date(schedule.lastRun * 1000)) }) }}</template>
        </span>
        <span v-if="schedule.lastError" class="block text-sm text-red">
          {{ t('schedules.failed', { error: api.errorMessage(schedule.lastError) }) }}
        </span>
      </span>
      <Button :loading="working === schedule.id" :disabled="working !== null" @click="runNow(schedule)">
        {{ t('schedules.run') }}
      </Button>
      <span class="flex">
        <button type="button" class="icon-button !size-9" :aria-label="`${t('schedules.edit')}: ${describeAction(schedule.plan)}`" :title="t('schedules.edit')" @click="editing = { id: schedule.id, plan: schedule.plan }">
          <PencilIcon class="size-icon-sm" aria-hidden="true" />
        </button>
        <button type="button" class="icon-button !size-9" :aria-label="`${t('schedules.delete')}: ${describeAction(schedule.plan)}`" :title="t('schedules.delete')" @click="remove(schedule)">
          <TrashIcon class="size-icon-sm" aria-hidden="true" />
        </button>
      </span>
      <Toggle
        :model-value="schedule.plan.enabled"
        :label="`${t('schedules.enabled')}: ${describeAction(schedule.plan)}`"
        @update:model-value="setEnabled(schedule, $event)"
      />
    </li>
  </ul>

  <ScheduleWindow
    v-if="editing"
    :server-id="serverId"
    :schedule-id="editing.id"
    :plan="editing.plan"
    @close="editing = null"
    @saved="onSaved"
  />
</template>

<style scoped>
.idea {
  display: flex;
  align-items: center;
  gap: 0.75rem;
  border: 1px solid var(--surface-5);
  border-radius: 0.875rem;
  background: var(--surface-3);
  padding: 0.875rem;
  color: var(--color-text-primary);
  font: inherit;
  font-size: 0.9375rem;
  font-weight: 510;
  line-height: 1.3;
  text-align: left;
  cursor: pointer;
  transition:
    background-color 0.12s,
    border-color 0.12s;
}
.idea:hover {
  border-color: var(--color-text-tertiary);
  background: var(--surface-4);
}
.idea:focus-visible {
  outline: none;
  box-shadow: 0 0 0 4px var(--brand-shadow);
}
</style>
