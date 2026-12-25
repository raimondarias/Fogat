<script setup lang="ts" generic="Unit extends string">
/** The unit of a number, inside its box. */
defineProps<{ units: { value: Unit; label: string; name?: string }[]; modelValue: Unit; label: string; disabled?: boolean }>();
defineEmits<{ 'update:modelValue': [value: Unit] }>();
</script>

<template>
  <span class="flex gap-0.5 rounded-lg bg-surface-2 p-0.5" role="group" :aria-label="label">
    <button
      v-for="unit in units"
      :key="unit.value"
      type="button"
      class="unit"
      :class="unit.value === modelValue ? 'unit-current' : ''"
      :aria-label="unit.name"
      :title="unit.name"
      :aria-pressed="unit.value === modelValue"
      :disabled="disabled"
      @click="$emit('update:modelValue', unit.value)"
    >
      {{ unit.label }}
    </button>
  </span>
</template>

<style scoped>
.unit {
  cursor: pointer;
  border: 0;
  border-radius: 0.375rem;
  background: transparent;
  padding: 0.125rem 0.5rem;
  color: var(--color-text-default);
  font: inherit;
  font-size: 0.8125rem;
  font-weight: 590;
}
.unit:hover {
  color: var(--color-text-primary);
}
.unit-current,
.unit-current:hover {
  background: var(--selected-bg);
  color: var(--color-text-primary);
}
</style>
