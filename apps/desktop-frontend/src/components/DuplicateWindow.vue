<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from 'vue';
import { useRouter } from 'vue-router';

import * as api from '../api';
import { progress, refreshServers, run, states } from '../composables/servers';
import { isBedrock } from '../composables/serverTabs';
import { bare, t, tBackend } from '../i18n';
import ModalWindow from './ModalWindow.vue';
import Notice from './Notice.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

const props = defineProps<{ server: api.ServerRecord }>();
const emit = defineEmits<{ close: [] }>();
const router = useRouter();

const name = ref(bare(t('duplicate.defaultName', { name: props.server.name })).slice(0, 60));
const copying = ref(false);
const source = props.server.id;
/** Java can stop writing for a moment; Bedrock has to be off. */
const restarts = computed(() => isBedrock(props.server.kind) && states.value[source]?.running);

/** Once it has begun it finishes, so the window stays to tell how it goes. */
function close() {
  if (!copying.value) emit('close');
}

async function duplicate() {
  if (copying.value || !name.value.trim()) return;
  copying.value = true;
  delete progress.value[source];
  let id: number | undefined;
  const done = await run(async () => {
    id = (await api.duplicateServer(source, name.value.trim())).id;
  }, t('duplicate.done'));
  await refreshServers();
  delete progress.value[source];
  copying.value = false;
  emit('close');
  if (done) await router.push(`/server/${id}`);
}

onBeforeUnmount(() => delete progress.value[source]);
</script>

<template>
  <ModalWindow :title="t('duplicate.title', { name: server.name })" @close="close">
    <form class="p-6" novalidate @submit.prevent="duplicate">
      <p class="m-0 leading-relaxed text-secondary">{{ t('duplicate.text') }}</p>
      <Notice v-if="restarts" kind="warning" class="mt-4">{{ t('running.restarts') }}</Notice>
      <label for="duplicate-name" class="mt-4 block font-semibold text-contrast">{{ t('create.name') }}</label>
      <Input id="duplicate-name" v-model="name" wrapper-class="mt-2 w-full" :maxlength="60" :disabled="copying" />
      <p v-if="copying" class="m-0 mt-3 text-sm text-secondary" aria-live="polite">{{ tBackend(progress[source] ?? '') }}</p>
      <div class="mt-5 flex justify-end gap-2">
        <Button :disabled="copying" @click="close">{{ t('common.cancel') }}</Button>
        <Button type="colored" native-type="submit" :loading="copying" :disabled="copying || !name.trim()">
          {{ t('duplicate.button') }}
        </Button>
      </div>
    </form>
  </ModalWindow>
</template>
