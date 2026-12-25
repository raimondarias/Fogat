<script setup lang="ts">
import { LoaderCircle } from 'lucide-vue-next';
import { computed, ref, watch } from 'vue';

import Sheet from '../../components/Sheet.vue';
import { run } from '../../feedback';
import { s, t } from '../../i18n';
import { ask, link, type Plan, type TaskAction } from '../../link';
import { ALL_DAYS, dayName, type Editing } from './tasks';

const props = defineProps<{ server: number; of: Editing }>();
const emit = defineEmits<{ close: []; saved: [] }>();
const { when } = props.of.plan;
const actions: TaskAction[] = ['restart', 'backup', 'command', 'start', 'stop'];
const action = ref<TaskAction>(props.of.plan.action);
const type = ref(when.type);
const two = (value: number) => String(value).padStart(2, '0');
const minute = when.type === 'daily' ? when.minute : 300;
const time = ref(`${two(Math.floor(minute / 60))}:${two(minute % 60)}`);
const days = ref(when.type === 'daily' ? [...when.days] : [...ALL_DAYS]);
const minutes = when.type === 'every' ? when.minutes : 60;
const unit = ref(minutes % 60 ? 1 : 60);
const amount = ref(String(minutes / unit.value));
const command = ref(props.of.plan.command);
const warning = ref(props.of.plan.warning);

const warns = computed(() => action.value === 'restart' || action.value === 'stop');
// The usual text follows the action until someone writes their own.
const usual = (of: TaskAction) => (of === 'restart' ? s('schedules.warningRestart') : of === 'stop' ? s('schedules.warningStop') : '');
watch(action, (now, before) => {
  if (!warning.value || warning.value === usual(before)) warning.value = usual(now);
});
const toggle = (day: number) => (days.value = days.value.includes(day) ? days.value.filter((one) => one !== day) : [...days.value, day]);

const every = computed(() => (/^\d+$/.test(amount.value.trim()) ? Number(amount.value) * unit.value : 0));
const everyOk = computed(() => every.value >= 5 && every.value <= 10_080);
const valid = computed(
  () => (type.value === 'daily' ? days.value.length > 0 && /^\d\d:\d\d/.test(time.value) : everyOk.value) && (action.value !== 'command' || command.value.trim() !== ''),
);

const saving = ref(false);
async function save() {
  if (!valid.value || saving.value) return;
  saving.value = true;
  const [hour = 0, minuteOfHour = 0] = time.value.split(':').map(Number);
  const plan: Plan = {
    action: action.value,
    when: type.value === 'daily' ? { type: 'daily', minute: hour * 60 + minuteOfHour, days: [...days.value].sort() } : { type: 'every', minutes: every.value },
    command: action.value === 'command' ? command.value.trim().replace(/^\//, '') : '',
    warning: warns.value ? warning.value.trim() : '',
    enabled: props.of.plan.enabled,
  };
  if (await run(() => ask({ do: 'saveTask', server: props.server, id: props.of.task?.id ?? null, plan }), s('schedules.saved'))) emit('saved');
  saving.value = false;
}
</script>

<template>
  <Sheet :title="of.task ? s('schedules.edit') : s('schedules.new')" @close="emit('close')">
    <form class="stack form" novalidate @submit.prevent="save">
      <div>
        <label for="task-action" class="label">{{ s('schedules.action') }}</label>
        <select id="task-action" v-model="action" class="field">
          <option v-for="one in actions" :key="one" :value="one">{{ s(`schedules.action.${one}`) }}</option>
        </select>
      </div>
      <div v-if="action === 'command'">
        <label for="task-command" class="label">{{ s('schedules.command') }}</label>
        <input id="task-command" v-model="command" class="field" type="text" maxlength="250" autocomplete="off" autocapitalize="none" autocorrect="off" spellcheck="false" />
        <p class="soft small hint">{{ s('schedules.commandHint') }}</p>
      </div>
      <div>
        <label for="task-when" class="label">{{ s('schedules.when') }}</label>
        <select id="task-when" v-model="type" class="field">
          <option value="daily">{{ s('schedules.when.daily') }}</option>
          <option value="every">{{ s('schedules.when.every') }}</option>
        </select>
      </div>
      <template v-if="type === 'daily'">
        <div>
          <label for="task-time" class="label">{{ s('schedules.time') }}</label>
          <input id="task-time" v-model="time" class="field" type="time" required />
        </div>
        <div role="group" :aria-label="s('schedules.days')">
          <span class="label" aria-hidden="true">{{ s('schedules.days') }}</span>
          <div class="days">
            <button v-for="day in ALL_DAYS" :key="day" type="button" class="day" :aria-pressed="days.includes(day)" @click="toggle(day)"><span aria-hidden="true">{{ dayName(day, 'short').slice(0, 2) }}</span><span class="sr">{{ dayName(day, 'long') }}</span></button>
          </div>
          <p v-if="!days.length" class="small hint wrong" role="alert">{{ s('schedules.daysNone') }}</p>
        </div>
      </template>
      <div v-else>
        <label for="task-every" class="label">{{ s('schedules.everyLabel') }}</label>
        <div class="row">
          <input id="task-every" v-model="amount" class="field amount" type="text" inputmode="numeric" maxlength="5" :aria-invalid="!everyOk" />
          <select v-model="unit" class="field" :aria-label="s('schedules.unit')">
            <option :value="1">{{ s('schedules.unit.minutes') }}</option>
            <option :value="60">{{ s('schedules.unit.hours') }}</option>
          </select>
        </div>
        <p class="small hint" :class="everyOk ? 'soft' : 'wrong'">{{ s('schedules.everyRange') }}</p>
      </div>
      <div v-if="warns">
        <label for="task-warning" class="label">{{ s('schedules.warning') }}</label>
        <input id="task-warning" v-model="warning" class="field" type="text" maxlength="250" autocomplete="off" />
        <p class="soft small hint">{{ s('schedules.warningHint') }}</p>
      </div>
      <div class="row">
        <button type="button" class="button grow" @click="emit('close')">{{ t('common.cancel') }}</button>
        <button type="submit" class="button main grow" :disabled="!valid || saving || link.phase !== 'online'"><LoaderCircle v-if="saving" class="spin" :size="20" aria-hidden="true" />{{ t('save.save') }}</button>
      </div>
    </form>
  </Sheet>
</template>

<style scoped>
.form {
  gap: 1.125rem;
}
.label {
  display: block;
  margin-bottom: 0.5rem;
  color: var(--strong);
  font-weight: 500;
}
.hint {
  margin-top: 0.375rem;
}
.wrong {
  color: var(--bad);
}
.amount {
  width: 6rem;
}
.days {
  display: grid;
  grid-template-columns: repeat(7, 1fr);
  gap: 0.375rem;
}
.day {
  min-height: 2.75rem;
  border-radius: 0.875rem;
  background: var(--raised);
  color: var(--text);
  transition: transform 0.35s var(--spring), background-color 0.2s;
}
.day:active {
  transform: scale(0.9);
}
.day[aria-pressed='true'] {
  background: var(--brand);
  color: var(--on-brand);
  font-weight: 600;
}
</style>
