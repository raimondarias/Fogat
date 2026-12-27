<script setup lang="ts">
/** Switch without visible text, for rows that already say what it is. */
defineProps<{ modelValue: boolean; label: string; disabled?: boolean }>();
const emit = defineEmits<{ 'update:modelValue': [value: boolean] }>();
</script>

<template>
  <button
    type="button"
    role="switch"
    :aria-checked="modelValue"
    :aria-label="label"
    :title="label"
    :disabled="disabled"
    class="group inline-flex shrink-0 cursor-pointer border-0 bg-transparent p-0 focus-visible:outline-none disabled:cursor-not-allowed disabled:opacity-50"
    @click="emit('update:modelValue', !modelValue)"
  >
    <span
      class="relative h-6 w-10 shrink-0 rounded-full transition-colors group-focus-visible:outline group-focus-visible:outline-1 group-focus-visible:outline-offset-1 group-focus-visible:outline-brand"
      :class="modelValue ? 'bg-brand' : 'bg-surface-4 shadow-[inset_0_0_0_1px_var(--surface-5)]'"
      aria-hidden="true"
    >
      <span
        class="absolute start-1 top-1 size-4 rounded-full transition-transform"
        :class="modelValue ? 'translate-x-4 rtl:-translate-x-4 bg-[--color-accent-contrast]' : 'bg-secondary group-hover:bg-contrast'"
      />
    </span>
  </button>
</template>
