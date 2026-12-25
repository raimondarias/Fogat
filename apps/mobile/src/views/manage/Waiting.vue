<script setup lang="ts">
import { t } from '../../i18n';

/** Until the PC answers, or why it did not. */
defineProps<{ failed: string }>();
defineEmits<{ retry: [] }>();
</script>

<template>
  <div v-if="failed" class="card stack">
    <p>{{ failed }}</p>
    <button type="button" class="button" @click="$emit('retry')">{{ t('common.retry') }}</button>
  </div>
  <div v-else class="stack">
    <span class="sr" role="status">{{ t('common.loading') }}</span>
    <div v-for="n in 4" :key="n" class="ghost" style="height: 4.5rem" />
  </div>
</template>
