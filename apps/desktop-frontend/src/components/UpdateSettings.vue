<script setup lang="ts">
import { DownloadIcon, RefreshCwIcon } from '@orbiont/assets';
import { computed, ref } from 'vue';

import { run } from '../composables/servers';
import { checkUpdates, checking, installUpdate, newVersion, updating } from '../composables/updates';
import { t } from '../i18n';
import ProgressBar from './ProgressBar.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

defineProps<{ version: string }>();

const checked = ref(false);
async function check() {
  checked.value = false;
  checked.value = await run(checkUpdates);
}
const step = computed(() => {
  if (!updating.value) return '';
  if (updating.value.step === 'stopping') return t('updates.stopping');
  return updating.value.step === 'installing' ? t('updates.installing') : t('updates.downloading');
});
const percent = computed(() => (updating.value?.step === 'downloading' ? updating.value.percent : null));
</script>

<template>
  <section class="flex max-w-xl flex-col gap-5">
    <div class="flex flex-wrap items-center gap-4">
      <div class="min-w-64 flex-1">
        <h3 class="panel-title">{{ newVersion ? t('updates.available', { version: newVersion.version }) : `Fogat ${version}` }}</h3>
        <p class="m-0 mt-1 text-secondary" aria-live="polite">
          {{ newVersion ? t('updates.current', { version }) : checked ? t('updates.latest') : t('updates.text') }}
        </p>
      </div>
      <Button v-if="newVersion" type="colored" :disabled="updating !== null" @click="run(installUpdate)">
        <DownloadIcon aria-hidden="true" /> {{ t('updates.install') }}
      </Button>
      <Button v-else :loading="checking" @click="check"><RefreshCwIcon aria-hidden="true" /> {{ t('updates.check') }}</Button>
    </div>
    <div v-if="updating">
      <p class="m-0 mb-2 flex gap-2 text-sm">
        <span class="flex-1" aria-live="polite">{{ step }}</span>
        <span v-if="percent !== null" class="font-semibold tabular-nums">{{ percent }}%</span>
      </p>
      <ProgressBar :percent="percent" :label="step" />
    </div>
    <div v-if="newVersion?.notes">
      <h4 class="field-label">{{ t('updates.notes') }}</h4>
      <p class="m-0 whitespace-pre-line break-words leading-relaxed text-secondary">{{ newVersion.notes }}</p>
    </div>
  </section>
</template>
