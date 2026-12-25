<script setup lang="ts">
import { computed, ref } from 'vue';

import { loadMemory, memory } from '../composables/memory';
import { formatRam, t } from '../i18n';
import Select from './Select.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

const SIZES_MB = [1, 2, 3, 4, 6, 8, 12, 16, 24, 32, 48, 64].map((gb) => gb * 1024);
const CUSTOM = 'custom';

const props = defineProps<{ id?: string; modelValue: number | undefined; disabled?: boolean }>();
const emit = defineEmits<{ 'update:modelValue': [value: number | undefined] }>();
void loadMemory();

/** Stays while typing: "4096" goes through sizes that are in the list. */
const typing = ref(false);
/** Only what fits in this PC, plus whatever it already had. */
const sizes = computed(() =>
  SIZES_MB.filter((mb) => mb === props.modelValue || mb < (memory.value?.totalMb ?? 16 * 1024 + 1)),
);
const choice = computed(() =>
  !typing.value && sizes.value.includes(props.modelValue ?? 0) ? String(props.modelValue) : CUSTOM,
);
const options = computed(() => [
  ...sizes.value.map((mb) => ({
    value: String(mb),
    label: mb === memory.value?.suggestedMb ? t('ram.recommended', { size: formatRam(mb) }) : formatRam(mb),
  })),
  { value: CUSTOM, label: t('create.ramCustom') },
]);

const tooSmall = computed(() => choice.value === CUSTOM && (props.modelValue ?? 0) < 512);
const tooMuch = computed(
  () => memory.value !== null && (props.modelValue ?? 0) > memory.value.totalMb * 0.75,
);

function choose(value: string) {
  typing.value = value === CUSTOM;
  if (value !== CUSTOM) emit('update:modelValue', Number(value));
}
</script>

<template>
  <div>
    <Select :id="id" :model-value="choice" :options="options" :disabled="disabled" @update:model-value="choose" />
    <Input
      v-if="choice === CUSTOM"
      :id="id ? `${id}-custom` : undefined"
      :model-value="modelValue"
      wrapper-class="mt-2 w-full"
      type="number"
      inputmode="numeric"
      :min="512"
      :step="256"
      :placeholder="t('create.ramPlaceholder')"
      :disabled="disabled"
      :error="tooSmall"
      :aria-label="t('create.ramPlaceholder')"
      required
      @update:model-value="emit('update:modelValue', typeof $event === 'number' ? $event : undefined)"
    >
      <template #trailing><span class="text-sm text-secondary">MB</span></template>
    </Input>
    <p v-if="tooSmall" class="field-error" role="alert">{{ t('ram.min') }}</p>
    <p v-else-if="tooMuch" class="m-0 mt-1.5 text-sm text-orange" role="status">
      {{ t('ram.tooMuch', { total: formatRam(Math.round((memory?.totalMb ?? 0) / 1024) * 1024) }) }}
    </p>
  </div>
</template>
