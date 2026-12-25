<script setup lang="ts">
import { computed, ref, watch } from 'vue';

import { t } from '../i18n';
import Select from './Select.vue';
import UnitSwitch from './UnitSwitch.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

/** Usual numbers in a list, and any other whole one written by hand. */
const props = defineProps<{
  id: string;
  /** `undefined` while what is written is not valid. */
  modelValue: number | undefined;
  options: { value: number; label: string }[];
  min: number;
  max: number;
  /** Says what the written number is, for a screen reader. */
  label: string;
  /** What to say when it is not valid. */
  invalid: string;
  /** From smallest to largest; `size` is how much one of it is worth. */
  units?: { value: string; label: string; name: string; size: number }[];
}>();
const emit = defineEmits<{ 'update:modelValue': [value: number | undefined] }>();
const CUSTOM = 'custom';

/** Stays while typing: "12" goes through numbers that are in the list. */
const typing = ref(false);
const text = ref('');
const unit = ref(props.units?.[0]?.value ?? '');
const sizeOf = (name: string) => props.units?.find((one) => one.value === name)?.size ?? 1;

const listed = computed(() => props.options.some((option) => option.value === props.modelValue));
const custom = computed(() => typing.value || !listed.value);
const choices = computed(() => [
  ...props.options.map(({ value, label }) => ({ value: String(value), label })),
  { value: CUSTOM, label: t('create.ramCustom') },
]);

function read(): number | undefined {
  if (!/^\d{1,6}$/.test(text.value.trim())) return undefined;
  const value = Number(text.value) * sizeOf(unit.value);
  return value >= props.min && value <= props.max ? value : undefined;
}
/** In the largest unit that says it without decimals. */
function show(value: number) {
  const best = [...(props.units ?? [])].reverse().find((one) => value >= one.size && value % one.size === 0);
  unit.value = best?.value ?? props.units?.[0]?.value ?? '';
  text.value = String(value / sizeOf(unit.value));
}
// From outside: saved, or put back.
watch(
  () => props.modelValue,
  (value) => {
    if (value === undefined || (typing.value && read() === value)) return;
    typing.value = false;
    show(value);
  },
  { immediate: true },
);

function choose(value: string) {
  typing.value = value === CUSTOM;
  if (value !== CUSTOM) emit('update:modelValue', Number(value));
  else if (read() === undefined) write(String(props.min));
}
function write(value: string) {
  typing.value = true;
  text.value = value;
  emit('update:modelValue', read());
}
function changeUnit(value: string) {
  unit.value = value;
  write(text.value);
}
</script>

<template>
  <div>
    <Select :id="id" :model-value="custom ? CUSTOM : String(modelValue)" :options="choices" @update:model-value="choose" />
    <Input
      v-if="custom"
      :id="`${id}-custom`"
      :model-value="text"
      wrapper-class="mt-2 w-full !pr-1"
      inputmode="numeric"
      autocomplete="off"
      :error="modelValue === undefined"
      :aria-label="label"
      @update:model-value="write(String($event ?? ''))"
    >
      <template v-if="units" #trailing>
        <UnitSwitch :model-value="unit" :units="units" :label="t('unit.label')" @update:model-value="changeUnit" />
      </template>
    </Input>
    <p v-if="modelValue === undefined" class="field-error" role="alert">{{ invalid }}</p>
  </div>
</template>
