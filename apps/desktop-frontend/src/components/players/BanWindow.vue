<script setup lang="ts">
import { computed, ref, useId } from 'vue';

import { usePlayerActions } from '../../composables/players';
import { t } from '../../i18n';
import ModalWindow from '../ModalWindow.vue';
import Select from '../Select.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

const props = defineProps<{ serverId: number; name: string }>();
const emit = defineEmits<{ close: []; changed: [] }>();
const { working, blocked, setList } = usePlayerActions(
  () => props.serverId,
  () => emit('changed'),
);
const id = useId();

const HOUR = 3600;
const DAY = 24 * HOUR;
const durations = computed(() => [
  { value: String(HOUR), label: t('players.duration.hour') },
  { value: String(6 * HOUR), label: t('players.duration.sixHours') },
  { value: String(DAY), label: t('players.duration.day') },
  { value: String(7 * DAY), label: t('players.duration.week') },
  { value: String(30 * DAY), label: t('players.duration.month') },
  { value: 'forever', label: t('players.duration.forever') },
  { value: 'custom', label: t('players.duration.custom') },
]);
const units = computed(() => [
  { value: String(HOUR), label: t('players.duration.hours') },
  { value: String(DAY), label: t('players.duration.days') },
]);
const reason = ref('');
const duration = ref('forever');
const amount = ref('1');
const unit = ref(String(DAY));

/** Seconds it lasts; `0` for good and `null` while it is not valid. */
const seconds = computed(() => {
  if (duration.value === 'forever') return 0;
  if (duration.value !== 'custom') return Number(duration.value);
  const value = amount.value.trim();
  return /^\d{1,4}$/.test(value) && Number(value) > 0 ? Number(value) * Number(unit.value) : null;
});

async function ban() {
  if (seconds.value === null || working.value || blocked.value) return;
  const until = seconds.value ? Math.floor(Date.now() / 1000) + seconds.value : undefined;
  if (await setList(props.name, 'bannedPlayers', true, reason.value, until)) emit('close');
}
</script>

<template>
  <ModalWindow :title="t('players.banTitle', { name })" @close="emit('close')">
    <form class="flex flex-col gap-4 overflow-y-auto p-6" @submit.prevent="ban">
      <p class="m-0 leading-relaxed">{{ t('players.banText') }}</p>
      <div>
        <label :for="`${id}-reason`" class="field-label">{{ t('players.reason') }}</label>
        <Input :id="`${id}-reason`" v-model="reason" wrapper-class="w-full" autocomplete="off" />
      </div>
      <div>
        <label :for="`${id}-duration`" class="field-label">{{ t('players.durationLabel') }}</label>
        <Select :id="`${id}-duration`" v-model="duration" :options="durations" />
        <div v-if="duration === 'custom'" class="mt-2 flex gap-2">
          <Input
            v-model="amount"
            wrapper-class="w-32"
            inputmode="numeric"
            autocomplete="off"
            :error="seconds === null"
            :aria-label="t('players.duration.amount')"
          />
          <Select v-model="unit" class="w-40" :options="units" :aria-label="t('players.duration.unit')" />
        </div>
        <p v-if="seconds === null" class="field-error" role="alert">{{ t('players.duration.invalid') }}</p>
      </div>
      <div class="flex justify-end gap-2">
        <Button @click="emit('close')">{{ t('common.cancel') }}</Button>
        <Button native-type="submit" type="colored" color="red" :loading="working" :disabled="blocked || seconds === null">
          {{ t('players.ban') }}
        </Button>
      </div>
    </form>
  </ModalWindow>
</template>
