<script setup lang="ts">
import { ExternalIcon } from '@orbiont/assets';

import { openLink } from '../api';
import { t } from '../i18n';

/** Always starts unchecked: only the person can accept the EULA. */
defineProps<{ modelValue: boolean; bedrock?: boolean }>();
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
      <span class="font-medium text-contrast">{{ t(bedrock ? 'eula.acceptBedrock' : 'eula.accept') }}</span>
    </label>
    <button type="button" class="link-button ms-7 mt-1 text-sm" @click="openLink('eula')">
      {{ t('eula.read') }} <ExternalIcon class="size-icon-sm shrink-0" aria-hidden="true" />
    </button>
    <button v-if="bedrock" type="button" class="link-button ms-4 mt-1 text-sm" @click="openLink('privacy')">
      {{ t('eula.privacy') }} <ExternalIcon class="size-icon-sm shrink-0" aria-hidden="true" />
    </button>
  </div>
</template>
