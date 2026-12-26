<script setup lang="ts">
import { ref } from 'vue';

import type * as api from '../api';
import { renameServer } from '../composables/serverActions';
import { t } from '../i18n';
import ModalWindow from './ModalWindow.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

const props = defineProps<{ server: api.ServerRecord }>();
const emit = defineEmits<{ close: [] }>();

const name = ref(props.server.name);
const saving = ref(false);

async function save() {
  if (saving.value || !name.value.trim()) return;
  if (name.value.trim() === props.server.name) return emit('close');
  saving.value = true;
  const done = await renameServer(props.server.id, name.value);
  saving.value = false;
  if (done) emit('close');
}
</script>

<template>
  <ModalWindow :title="t('serverMenu.renameTitle', { name: server.name })" @close="emit('close')">
    <form class="p-6" novalidate @submit.prevent="save">
      <label for="rename-name" class="field-label">{{ t('create.name') }}</label>
      <Input id="rename-name" v-model="name" wrapper-class="w-full" :maxlength="60" />
      <div class="mt-5 flex justify-end gap-2">
        <Button @click="emit('close')">{{ t('common.cancel') }}</Button>
        <Button type="colored" native-type="submit" :loading="saving" :disabled="saving || !name.trim()">
          {{ t('common.save') }}
        </Button>
      </div>
    </form>
  </ModalWindow>
</template>
