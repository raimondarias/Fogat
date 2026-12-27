<script setup lang="ts">
import { HistoryIcon, SaveIcon } from '@orbiont/assets';

import { t } from '../i18n';
import FloatingBar from './FloatingBar.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

/** Appears by itself while there are unsaved changes: pages have no save button. */
defineProps<{ shown: boolean; saving?: boolean; disabled?: boolean; narrow?: boolean }>();
defineEmits<{ save: []; reset: [] }>();
</script>

<template>
  <FloatingBar :shown="shown || Boolean(saving)" :label="t('changes.text')">
    <p class="m-0 font-semibold text-contrast" :class="narrow ? 'w-full' : 'min-w-40 flex-1'">{{ t('changes.text') }}</p>
    <Button type="quiet" :disabled="saving" @click="$emit('reset')">
      <HistoryIcon aria-hidden="true" /> {{ t('changes.reset') }}
    </Button>
    <Button type="colored" :class="narrow ? 'ms-auto' : ''" :loading="saving" :disabled="disabled" @click="$emit('save')">
      <SaveIcon aria-hidden="true" /> {{ t('common.save') }}
    </Button>
  </FloatingBar>
</template>
