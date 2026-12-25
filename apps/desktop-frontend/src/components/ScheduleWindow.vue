<script setup lang="ts">
import { computed, ref, watch } from 'vue';

import * as api from '../api';
import type { ScheduleAction, SchedulePlan } from '../api';
import { run } from '../composables/servers';
import { t } from '../i18n';
import { ALL_DAYS, dayName } from '../schedules';
import ModalWindow from './ModalWindow.vue';
import Select from './Select.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

const props = defineProps<{ serverId: number; scheduleId: number | null; plan: SchedulePlan }>();
const emit = defineEmits<{ close: []; saved: [] }>();

const { when } = props.plan;
const action = ref<string>(props.plan.action);
const type = ref<string>(when.type);
const minuteOfDay = when.type === 'daily' ? when.minute : 300;
const hour = ref(String(Math.floor(minuteOfDay / 60)));
const minute = ref(String(minuteOfDay % 60));
const days = ref(when.type === 'daily' ? [...when.days] : [...ALL_DAYS]);
const interval = when.type === 'every' ? when.minutes : 60;
const unit = ref(interval % 60 ? '1' : '60');
const amount = ref<number | undefined>(interval / Number(unit.value));
const command = ref(props.plan.command);
const warning = ref(props.plan.warning);

const actions: ScheduleAction[] = ['restart', 'backup', 'command', 'start', 'stop'];
const pad = (value: number) => String(value).padStart(2, '0');
const hours = Array.from({ length: 24 }, (_, value) => ({ value: String(value), label: pad(value) }));
// Every five minutes, plus the one it already had.
const minutes = [...new Set([...Array.from({ length: 12 }, (_, i) => i * 5), minuteOfDay % 60])]
  .sort((a, b) => a - b)
  .map((value) => ({ value: String(value), label: pad(value) }));

const warns = computed(() => action.value === 'restart' || action.value === 'stop');
// The usual text follows the action until someone writes their own.
const usual = (name: string) =>
  name === 'restart' ? t('schedules.warningRestart') : name === 'stop' ? t('schedules.warningStop') : '';
watch(action, (now, before) => {
  if (warning.value === usual(before) || !warning.value) warning.value = usual(now);
});

function toggleDay(day: number) {
  days.value = days.value.includes(day) ? days.value.filter((other) => other !== day) : [...days.value, day];
}

const every = computed(() => Math.round((amount.value ?? 0) * Number(unit.value)));
const everyOk = computed(() => every.value >= 5 && every.value <= 10_080);
const valid = computed(
  () =>
    (type.value === 'daily' ? days.value.length > 0 : everyOk.value) &&
    (action.value !== 'command' || command.value.trim().length > 0),
);

const saving = ref(false);
async function save() {
  if (!valid.value) return;
  saving.value = true;
  const plan: SchedulePlan = {
    action: action.value as ScheduleAction,
    when:
      type.value === 'daily'
        ? { type: 'daily', minute: Number(hour.value) * 60 + Number(minute.value), days: [...days.value].sort() }
        : { type: 'every', minutes: every.value },
    command: action.value === 'command' ? command.value.trim().replace(/^\//, '') : '',
    warning: warns.value ? warning.value.trim() : '',
    enabled: props.plan.enabled,
  };
  if (await run(() => api.saveSchedule(props.serverId, props.scheduleId, plan), t('schedules.saved'))) emit('saved');
  saving.value = false;
}
</script>

<template>
  <ModalWindow :title="scheduleId === null ? t('schedules.new') : t('schedules.edit')" @close="emit('close')">
    <form class="flex min-h-0 flex-col" novalidate @submit.prevent="save">
      <div class="flex min-h-0 flex-col gap-5 overflow-y-auto p-6">
        <div>
          <label for="task-action" class="field-label">{{ t('schedules.action') }}</label>
          <Select
            id="task-action"
            v-model="action"
            :options="actions.map((value) => ({ value, label: t(`schedules.action.${value}`) }))"
          />
        </div>
        <div v-if="action === 'command'">
          <label for="task-command" class="field-label">{{ t('schedules.command') }}</label>
          <Input id="task-command" v-model="command" wrapper-class="w-full" input-class="font-mono !text-sm" placeholder="say Hola" :maxlength="250" autocomplete="off" autocapitalize="off" :spellcheck="false" />
          <p class="field-hint">{{ t('schedules.commandHint') }}</p>
        </div>
        <div class="grid grid-cols-2 gap-x-5">
          <div>
            <label for="task-when" class="field-label">{{ t('schedules.when') }}</label>
            <Select
              id="task-when"
              v-model="type"
              :options="[
                { value: 'daily', label: t('schedules.when.daily') },
                { value: 'every', label: t('schedules.when.every') },
              ]"
            />
          </div>
          <div v-if="type === 'daily'" role="group" :aria-label="t('schedules.time')">
            <span class="field-label">{{ t('schedules.time') }}</span>
            <div class="flex items-center gap-2">
              <Select v-model="hour" class="flex-1" :options="hours" :aria-label="t('schedules.hour')" />
              <span class="font-bold text-secondary" aria-hidden="true">:</span>
              <Select v-model="minute" class="flex-1" :options="minutes" :aria-label="t('schedules.minute')" />
            </div>
          </div>
          <div v-else>
            <label for="task-every" class="field-label">{{ t('schedules.everyLabel') }}</label>
            <div class="flex items-center gap-2">
              <Input id="task-every" v-model="amount" wrapper-class="w-24" type="number" inputmode="numeric" :min="1" :error="!everyOk" />
              <Select
                v-model="unit"
                class="flex-1"
                :aria-label="t('schedules.unit')"
                :options="[
                  { value: '1', label: t('schedules.unit.minutes') },
                  { value: '60', label: t('schedules.unit.hours') },
                ]"
              />
            </div>
            <p :class="everyOk ? 'field-hint' : 'field-error'">{{ t('schedules.everyRange') }}</p>
          </div>
        </div>
        <div v-if="type === 'daily'" role="group" :aria-label="t('schedules.days')">
          <span class="field-label">{{ t('schedules.days') }}</span>
          <div class="grid grid-cols-7 gap-2">
            <button
              v-for="day in ALL_DAYS"
              :key="day"
              type="button"
              class="day"
              :aria-pressed="days.includes(day)"
              :title="dayName(day, 'long')"
              @click="toggleDay(day)"
            >
              {{ dayName(day, 'short') }}
            </button>
          </div>
          <p v-if="!days.length" class="field-error" role="alert">{{ t('schedules.daysNone') }}</p>
        </div>
        <div v-if="warns">
          <label for="task-warning" class="field-label">{{ t('schedules.warning') }}</label>
          <Input id="task-warning" v-model="warning" wrapper-class="w-full" :maxlength="250" autocomplete="off" />
          <p class="field-hint">{{ t('schedules.warningHint') }}</p>
        </div>
      </div>
      <footer class="flex justify-end gap-2 border-0 border-t border-solid border-surface-5 px-6 py-4">
        <Button @click="emit('close')">{{ t('common.cancel') }}</Button>
        <Button type="colored" native-type="submit" :loading="saving" :disabled="!valid">
          {{ scheduleId === null ? t('schedules.create') : t('common.save') }}
        </Button>
      </footer>
    </form>
  </ModalWindow>
</template>

<style scoped>
.day {
  border: 1px solid var(--surface-5);
  border-radius: 0.75rem;
  background: transparent;
  padding: 0.5rem 0;
  color: var(--color-text-default);
  font: inherit;
  font-size: 0.875rem;
  font-weight: 600;
  cursor: pointer;
  transition:
    background-color 0.1s,
    border-color 0.1s;
}
.day:hover {
  background: var(--surface-3);
}
.day[aria-pressed='true'] {
  border-color: var(--color-brand);
  background: var(--color-brand-highlight);
  color: var(--color-text-primary);
}
.day:focus-visible {
  outline: none;
  box-shadow: 0 0 0 4px var(--brand-shadow);
}
</style>
