<script setup lang="ts">
import { useId } from 'vue';

import type { PhoneRole } from '../api';
import { t } from '../i18n';

const model = defineModel<PhoneRole | ''>({ required: true });
const name = useId();
const ROLES = ['view', 'moderate', 'admin'] as const;
</script>

<template>
  <fieldset class="m-0 flex min-w-0 flex-col gap-2.5 border-0 p-0">
    <legend class="mb-2.5 p-0 font-semibold text-contrast">{{ t('phones.roleLabel') }}</legend>
    <label v-for="role in ROLES" :key="role" class="choice">
      <input v-model="model" type="radio" :name="name" :value="role" class="sr-only" />
      <span class="flex items-start gap-3">
        <span class="choice-mark mt-1 shrink-0" aria-hidden="true" />
        <span>
          <span class="block font-semibold">{{ t(`phones.role.${role}`) }}</span>
          <span class="block text-sm text-secondary">{{ t(`phones.role.${role}Text`) }}</span>
        </span>
      </span>
    </label>
  </fieldset>
</template>
