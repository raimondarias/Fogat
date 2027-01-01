<script setup lang="ts">
import { computed, ref, watch } from 'vue';

import { loadMemory, memory } from '../composables/memory';
import { formatLocale, formatRam, t } from '../i18n';
import Select from './Select.vue';
import UnitSwitch from './UnitSwitch.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

const SIZES_MB = [1, 2, 3, 4, 6, 8, 12, 16, 24, 32, 48, 64].map((gb) => gb * 1024);
const CUSTOM = 'custom';

const props = defineProps<{ id?: string; modelValue: number | undefined; disabled?: boolean; totalMb?: number | null }>();
const emit = defineEmits<{ 'update:modelValue': [value: number | undefined] }>();
void loadMemory();
/** Of the device that has the server, which may be another one. */
const total = computed(() => props.totalMb ?? memory.value?.totalMb ?? null);

/** Stays while typing: "4096" goes through sizes that are in the list. */
const typing = ref(false);
/** Only what fits in this PC, plus whatever it already had. */
const sizes = computed(() =>
  SIZES_MB.filter((mb) => mb === props.modelValue || mb < (total.value ?? 16 * 1024 + 1)),
);
const choice = computed(() =>
  !typing.value && sizes.value.includes(props.modelValue ?? 0) ? String(props.modelValue) : CUSTOM,
);
const options = computed(() => [
  ...sizes.value.map((mb) => ({
    value: String(mb),
    label: formatRam(mb),
  })),
  { value: CUSTOM, label: t('create.ramCustom') },
]);

const tooSmall = computed(() => choice.value === CUSTOM && (props.modelValue ?? 0) < 512);
const tooMuch = computed(
  () => total.value !== null && (props.modelValue ?? 0) > total.value * 0.75,
);

type Unit = 'GB' | 'MB';
const UNITS: { value: Unit; label: string }[] = [{ value: 'GB', label: 'GB' }, { value: 'MB', label: 'MB' }];
const toMb = (amount: number, from: Unit) => Math.round(from === 'GB' ? amount * 1024 : amount);
/** Two decimals are enough for any size a person would write. */
const inGb = (mb: number) => Math.round((mb / 1024) * 100) / 100;
function written(mb: number | undefined, as: Unit): string {
  if (mb === undefined) return '';
  return as === 'MB' ? String(mb) : inGb(mb).toLocaleString(formatLocale.value, { useGrouping: false });
}

const unit = ref<Unit>('GB');
const text = ref('');
/** Both "1.5" and "1,5" are understood. */
function read(value: string): number | undefined {
  const clean = value.trim().replace(',', '.');
  return /^(\d+\.?\d*|\.\d+)$/.test(clean) ? toMb(Number(clean), unit.value) : undefined;
}
// From outside: a size that would lose its exact value in GB is shown in MB.
watch(
  () => props.modelValue,
  (mb) => {
    if (read(text.value) === mb) return;
    if (mb !== undefined && toMb(inGb(mb), 'GB') !== mb) unit.value = 'MB';
    text.value = written(mb, unit.value);
  },
  { immediate: true },
);
function write(value: string) {
  text.value = value;
  emit('update:modelValue', read(value));
}
function changeUnit(next: Unit) {
  const mb = props.modelValue;
  unit.value = next;
  text.value = written(mb, next);
  if (mb !== undefined) emit('update:modelValue', read(text.value));
}

function choose(value: string) {
  typing.value = value === CUSTOM;
  if (value === CUSTOM) {
    unit.value = 'GB';
    write(written(props.modelValue, 'GB'));
  } else emit('update:modelValue', Number(value));
}
</script>

<template>
  <div>
    <Select :id="id" :model-value="choice" :options="options" :disabled="disabled" @update:model-value="choose" />
    <Input
      v-if="choice === CUSTOM"
      :id="id ? `${id}-custom` : undefined"
      :model-value="text"
      wrapper-class="mt-2 w-full !pe-1"
      :inputmode="unit === 'GB' ? 'decimal' : 'numeric'"
      autocomplete="off"
      :placeholder="unit === 'GB' ? written(1536, 'GB') : '1536'"
      :disabled="disabled"
      :error="tooSmall"
      :aria-label="t('ram.custom', { unit })"
      required
      @update:model-value="write(String($event ?? ''))"
    >
      <template #trailing>
        <span v-if="unit === 'GB' && modelValue" class="whitespace-nowrap text-sm text-secondary">{{ modelValue }} MB</span>
        <UnitSwitch :model-value="unit" :units="UNITS" :label="t('ram.unit')" :disabled="disabled" @update:model-value="changeUnit" />
      </template>
    </Input>
    <p v-if="tooSmall" class="field-error" role="alert">{{ t('ram.min') }}</p>
    <p v-else-if="tooMuch" class="m-0 mt-1.5 text-sm text-orange" role="status">
      {{ t('ram.tooMuch', { total: formatRam(Math.round((total ?? 0) / 1024) * 1024) }) }}
    </p>
  </div>
</template>
