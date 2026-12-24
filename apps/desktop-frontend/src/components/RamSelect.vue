<script setup lang="ts">
import { computed, ref, watch } from 'vue';

import { t } from '../i18n';
import Select from './Select.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

const PRESETS_MB = [1024, 2048, 4096, 8192, 16384];
const CUSTOM = 'custom';

const props = withDefaults(
  defineProps<{
    id?: string;
    modelValue: number | undefined;
    disabled?: boolean;
  }>(),
  { disabled: false },
);

const emit = defineEmits<{ 'update:modelValue': [value: number | undefined] }>();

const preset = ref<string>(
  PRESETS_MB.includes(props.modelValue as number) ? String(props.modelValue) : CUSTOM,
);

const options = computed(() => [
  ...PRESETS_MB.map((mb) => ({ value: String(mb), label: `${mb / 1024} GB` })),
  { value: CUSTOM, label: t('create.ramCustom') },
]);

watch(preset, (value) => {
  if (value !== CUSTOM) emit('update:modelValue', Number(value));
});

watch(
  () => props.modelValue,
  (value) => {
    if (value === undefined) return;
    preset.value = PRESETS_MB.includes(value) ? String(value) : CUSTOM;
  },
);

function onCustomInput(value: string | number | undefined) {
  emit('update:modelValue', typeof value === 'number' ? value : undefined);
}
</script>

<template>
  <div>
    <Select :id="id" v-model="preset" :options="options" :disabled="disabled" />
    <Input
      v-if="preset === CUSTOM"
      :id="id ? `${id}-custom` : undefined"
      :model-value="modelValue"
      wrapper-class="mt-2 w-full"
      type="number"
      inputmode="numeric"
      :min="1"
      :placeholder="t('create.ramPlaceholder')"
      :disabled="disabled"
      :aria-label="t('create.ram')"
      required
      @update:model-value="onCustomInput"
    />
  </div>
</template>
