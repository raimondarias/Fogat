<script setup lang="ts">
defineProps<{ modelValue: boolean; label: string; hint?: string; disabled?: boolean }>();
const emit = defineEmits<{ 'update:modelValue': [value: boolean] }>();
</script>

<template>
  <button
    type="button"
    role="switch"
    :aria-checked="modelValue"
    :disabled="disabled"
    class="group flex w-full cursor-pointer items-center gap-4 border-0 bg-transparent p-0 text-start text-base text-primary focus-visible:outline-none disabled:cursor-not-allowed disabled:opacity-50"
    @click="emit('update:modelValue', !modelValue)"
  >
    <span class="min-w-0 flex-1">
      <span class="block font-semibold text-contrast">{{ label }}</span>
      <span v-if="hint" class="mt-0.5 block text-sm text-secondary">{{ hint }}</span>
    </span>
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
