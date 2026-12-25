<script setup lang="ts">
import { pending, stop } from '../composables/servers';
import { t } from '../i18n';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Notice from './Notice.vue';

/** Explains why something is disabled and offers the way out right there. */
defineProps<{ serverId: number; text: string }>();
</script>

<template>
  <Notice>
    {{ text }}
    <template #actions>
      <Button :loading="pending[serverId] !== undefined" @click="stop(serverId)">
        {{ t('actions.stop') }}
      </Button>
    </template>
  </Notice>
</template>
