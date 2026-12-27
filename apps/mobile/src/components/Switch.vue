<script setup lang="ts">
/** Its label is whatever it is put inside. */
const on = defineModel<boolean>({ required: true });
defineProps<{ disabled?: boolean }>();
</script>

<template>
  <input v-model="on" type="checkbox" role="switch" class="switch" :disabled="disabled" />
</template>

<style scoped>
.switch {
  position: relative;
  flex-shrink: 0;
  width: 3.125rem;
  height: 1.875rem;
  margin: 0;
  border-radius: 1rem;
  background: var(--soft);
  appearance: none;
  -webkit-appearance: none;
  cursor: pointer;
  transition: background-color 0.25s, opacity 0.2s;
}
.switch::before {
  content: '';
  position: absolute;
  top: 0.1875rem;
  inset-inline-start: 0.1875rem;
  width: 1.5rem;
  height: 1.5rem;
  border-radius: 1rem;
  background: #fff;
  transition: transform 0.35s var(--spring), width 0.2s;
}
.switch:checked {
  background: var(--brand);
}
.switch:checked::before {
  transform: translateX(calc(var(--way) * 1.25rem));
}
.switch:active:not(:disabled)::before {
  width: 1.75rem;
}
.switch:checked:active:not(:disabled)::before {
  transform: translateX(calc(var(--way) * 1rem));
}
.switch:disabled {
  opacity: 0.45;
  cursor: default;
}
</style>
