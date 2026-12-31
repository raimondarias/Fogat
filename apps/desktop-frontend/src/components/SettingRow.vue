<script setup lang="ts">
import { computed, useId } from 'vue';

import { t } from '../i18n';
import Select from './Select.vue';
import Switch from './Switch.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

/** One setting: what it is on the left, its control on the right. */
const props = defineProps<{
  modelValue: string | undefined;
  /** Name inside the file, always visible for whoever follows a guide. */
  name: string;
  label?: string;
  hint?: string;
  type: 'switch' | 'number' | 'text' | 'secret' | 'select';
  options?: { value: string; label: string }[];
  min?: number;
  max?: number;
  /** Numbers without decimals. */
  integer?: boolean;
  changed?: boolean;
  disabled?: boolean;
}>();
const emit = defineEmits<{ 'update:modelValue': [value: string] }>();
const id = useId();
const value = computed(() => props.modelValue ?? '');

const error = computed(() => {
  if (props.type !== 'number') return '';
  const number = Number(value.value);
  const inRange = number >= (props.min ?? -Infinity) && number <= (props.max ?? Infinity);
  const shape = props.integer ? /^-?\d+$/ : /^-?\d+(\.\d+)?$/;
  if (shape.test(value.value.trim()) && inRange) return '';
  if (props.integer) return t('gamerules.integer', { min: props.min ?? '', max: props.max ?? '' });
  return props.min === undefined
    ? t('props.number')
    : t('props.range', { min: props.min, max: props.max ?? '' });
});
</script>

<template>
  <div class="setting" :class="changed ? 'setting-changed' : ''">
    <Switch
      v-if="type === 'switch'"
      :model-value="value.toLowerCase() === 'true'"
      :label="label ?? name"
      :hint="hint"
      :disabled="disabled"
      @update:model-value="emit('update:modelValue', String($event))"
    />
    <div v-else class="flex flex-wrap items-center gap-x-6 gap-y-2">
      <div class="min-w-52 flex-1">
        <label :for="id" class="block break-words font-semibold text-contrast">{{ label ?? name }}</label>
        <p v-if="hint" class="m-0 mt-0.5 text-sm text-secondary">{{ hint }}</p>
      </div>
      <div class="w-64 shrink-0 max-md:w-full">
        <Select
          v-if="type === 'select'"
          :id="id"
          :model-value="value"
          :options="options ?? []"
          :disabled="disabled"
          @update:model-value="emit('update:modelValue', $event)"
        />
        <Input
          v-else
          :id="id"
          :model-value="value"
          wrapper-class="w-full"
          :type="type === 'secret' ? 'password' : 'text'"
          :inputmode="type === 'number' ? 'numeric' : 'text'"
          autocomplete="off"
          :spellcheck="false"
          :error="Boolean(error)"
          :disabled="disabled"
          @update:model-value="emit('update:modelValue', String($event ?? ''))"
        />
        <p v-if="error" class="field-error" role="alert">{{ error }}</p>
      </div>
    </div>
    <code v-if="label" class="mt-1 block break-all text-xs text-secondary">{{ name }}</code>
  </div>
</template>

<style scoped>
.setting {
  position: relative;
  padding: 0.875rem 0;
  border-bottom: 1px solid var(--surface-5);
}
.setting:last-child {
  border-bottom: 0;
}
.setting::before {
  position: absolute;
  inset-block: 0.875rem;
  inset-inline-start: -0.75rem;
  width: 3px;
  border-radius: 3px;
  background: var(--color-brand);
  opacity: 0;
  transition: opacity 0.15s;
  content: '';
}
.setting-changed::before {
  opacity: 1;
}
</style>
