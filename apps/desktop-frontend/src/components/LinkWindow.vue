<script setup lang="ts">
import { formatDate, t } from '../i18n';
import CopyField from './CopyField.vue';
import ModalWindow from './ModalWindow.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

/** An invitation link, to send it. */
defineProps<{ address: string; expires: number }>();
const emit = defineEmits<{ close: [] }>();
</script>

<template>
  <ModalWindow :title="t('access.linkReady')" @close="emit('close')">
    <div class="flex flex-col gap-4 p-6">
      <CopyField :value="address" primary />
      <p class="m-0 leading-relaxed text-secondary">{{ t('access.linkOnce', { date: formatDate(new Date(expires * 1000).toISOString(), true) }) }}</p>
      <div class="flex justify-end"><Button @click="emit('close')">{{ t('common.close') }}</Button></div>
    </div>
  </ModalWindow>
</template>
