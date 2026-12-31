<script setup lang="ts" generic="T extends string">
import { narrow } from '../composables/shell';
import { useId } from 'vue';

/** A few options side by side, only one at a time. */
defineProps<{ label: string; hint?: string; options: { value: T; label: string }[]; columns?: number }>();
const model = defineModel<T>({ required: true });
const name = useId();
</script>

<template>
  <fieldset class="m-0 min-w-0 border-0 p-0">
    <legend class="p-0 font-semibold text-contrast">{{ label }}</legend>
    <p v-if="hint" class="m-0 mt-0.5 text-sm text-secondary">{{ hint }}</p>
    <div class="mt-3 grid gap-2.5" :style="{ gridTemplateColumns: `repeat(${narrow ? Math.min(2, columns ?? options.length) : (columns ?? options.length)}, minmax(0, 1fr))` }">
      <label v-for="option in options" :key="option.value" class="choice">
        <input v-model="model" type="radio" :name="name" :value="option.value" class="sr-only" />
        <slot :value="option.value" />
        <span class="flex items-center gap-2 font-semibold">
          <span class="choice-mark" aria-hidden="true" /> {{ option.label }}
        </span>
      </label>
    </div>
  </fieldset>
</template>
