<script setup lang="ts">
import { ref } from 'vue';

import { run } from '../feedback';
import { t } from '../i18n';
import { allowPc, declinePc, link } from '../link';
import Sheet from './Sheet.vue';

/** Asked once for each PC: paired once, it works in both directions. */
const working = ref(false);
async function answer(yes: boolean) {
  if (working.value) return;
  working.value = true;
  const pc = link.pc;
  await run(() => (yes ? allowPc() : declinePc()), yes ? t('both.allowed', { pc }) : undefined);
  working.value = false;
}
</script>

<template>
  <Transition name="sheet" appear>
    <Sheet v-if="link.offering" :key="link.room" :title="t('both.title', { pc: link.pc })" @close="answer(false)">
      <p>{{ t('both.text') }}</p>
      <div class="row">
        <button type="button" class="button grow" :disabled="working" @click="answer(false)">{{ t('common.notNow') }}</button>
        <button type="button" class="button main grow" :disabled="working" @click="answer(true)">{{ t('both.allow') }}</button>
      </div>
    </Sheet>
  </Transition>
</template>
