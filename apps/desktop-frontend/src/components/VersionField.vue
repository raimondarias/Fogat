<script setup lang="ts">
import { computed } from 'vue';

import { isBedrock } from '../composables/serverTabs';
import { t } from '../i18n';
import Notice from './Notice.vue';
import Select from './Select.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

/** Choice of a version, while its list loads or when it could not. */
const props = defineProps<{ id: string; kind: string; versions: string[]; loading: boolean; error: string }>();
const version = defineModel<string>({ required: true });
const emit = defineEmits<{ retry: [] }>();
const options = computed(() =>
  props.loading
    ? [{ value: '', label: t('create.versionsLoading') }]
    : props.versions.map((v) => ({ value: v, label: v })),
);
</script>

<template>
  <Notice v-if="error" kind="error">
    {{ error }}
    <template #actions>
      <Button @click="emit('retry')">{{ t('common.retry') }}</Button>
    </template>
  </Notice>
  <template v-else>
    <Select :id="id" v-model="version" :options="options" :disabled="loading" />
    <p class="field-hint">{{ t(isBedrock(kind) ? 'create.versionBedrock' : 'create.versionHint') }}</p>
  </template>
</template>
