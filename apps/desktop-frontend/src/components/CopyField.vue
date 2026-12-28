<script setup lang="ts">
import { CopyIcon } from '@orbiont/assets';

import { privateValue, streamerMode } from '../composables/privacy';
import { copyText } from '../composables/servers';
import { t } from '../i18n';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

defineProps<{ value: string; primary?: boolean }>();
</script>

<template>
  <div class="flex items-center gap-2 rounded-xl border border-solid border-surface-5 bg-surface-1 p-1.5 ps-4">
    <code class="min-w-0 flex-1 select-all truncate font-mono text-base text-contrast">{{ privateValue(value) }}</code>
    <Button
      :type="primary ? 'colored' : 'base'"
      :aria-label="streamerMode ? t('common.copy') : `${t('common.copy')}: ${value}`"
      @click="copyText(value)"
    >
      <CopyIcon aria-hidden="true" /> {{ t('common.copy') }}
    </Button>
  </div>
</template>
