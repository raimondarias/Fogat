<script setup lang="ts">
import { openLink } from '../api';
import { t } from '../i18n';

/** Always starts unchecked: only the person can accept the EULA. */
defineProps<{ modelValue: boolean }>();
const emit = defineEmits<{ 'update:modelValue': [value: boolean] }>();
</script>

<template>
  <div>
    <label class="flex cursor-pointer items-start gap-3">
      <input
        type="checkbox"
        class="check mt-[3px]"
        :checked="modelValue"
        @change="emit('update:modelValue', ($event.target as HTMLInputElement).checked)"
      />
      <span class="font-medium text-contrast">{{ t('eula.accept') }}</span>
    </label>
    <button type="button" class="link-button ml-7 mt-1 text-sm" @click="openLink('eula')">
      {{ t('eula.read') }}
    </button>
  </div>
</template>
