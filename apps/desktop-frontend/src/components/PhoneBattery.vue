<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue';

import { askBattery, batteryIsFree } from '../api';
import { t } from '../i18n';
import Notice from './Notice.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

/** Android would close the servers to save battery. It is changed outside Fogat. */
const saving = ref(false);
async function look() {
  if (!document.hidden) saving.value = !(await batteryIsFree().catch(() => true));
}
onMounted(() => {
  void look();
  document.addEventListener('visibilitychange', look);
});
onBeforeUnmount(() => document.removeEventListener('visibilitychange', look));
</script>

<template>
  <Notice v-if="saving" kind="warning">
    {{ t('phone.battery') }}
    <template #actions>
      <Button @click="askBattery()">{{ t('phone.batteryAllow') }}</Button>
    </template>
  </Notice>
</template>
