<script setup lang="ts">
import { BatteryWarning } from 'lucide-vue-next';
import { onMounted, onUnmounted, ref } from 'vue';

import { run } from '../feedback';
import { native } from '../here';
import { t } from '../i18n';

/** Android would close the servers to save battery. It is changed outside Fogat. */
const saving = ref(false);
async function look() {
  if (!document.hidden) saving.value = !(await native<boolean>('here_battery').catch(() => true));
}
onMounted(() => {
  void look();
  document.addEventListener('visibilitychange', look);
});
onUnmounted(() => document.removeEventListener('visibilitychange', look));
</script>

<template>
  <section v-if="saving" class="card row">
    <BatteryWarning :size="22" class="mark" aria-hidden="true" />
    <div class="grow stack text">
      <p>{{ t('here.battery') }}</p>
      <div><button type="button" class="button" @click="run(() => native('here_ask_battery'))">{{ t('here.batteryAllow') }}</button></div>
    </div>
  </section>
</template>

<style scoped>
.card {
  align-items: flex-start;
}
.mark {
  color: var(--warn);
}
.text {
  gap: 0.75rem;
}
</style>
