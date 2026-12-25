<script setup lang="ts">
import { t } from '../i18n';
import CopyField from './CopyField.vue';

/** Address and port apart, as Minecraft Bedrock asks for them. */
defineProps<{ host: string; port: number; primary?: boolean }>();
</script>

<template>
  <div class="flex flex-wrap gap-3">
    <div class="min-w-0 max-w-full">
      <p class="field-label">{{ t('bedrock.address') }}</p>
      <CopyField :value="host" :primary="primary" />
    </div>
    <div>
      <p class="field-label">{{ t('bedrock.port') }}</p>
      <CopyField :value="String(port)" :primary="primary" />
    </div>
  </div>
</template>
