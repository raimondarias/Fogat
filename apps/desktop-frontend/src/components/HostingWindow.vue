<script setup lang="ts">
import { computed, onMounted, ref, useId } from 'vue';

import * as api from '../api';
import type { HostedServer, ServerRecord } from '../api';
import { confirm } from '../composables/feedback';
import { moves, moveToXeroHost } from '../composables/hosting';
import { run } from '../composables/servers';
import { useProgress } from '../composables/tasks';
import { formatSize, t } from '../i18n';
import { MARK_HEIGHT, MARK_PATH, MARK_WIDTH } from '../xeroHostScene';
import CopyField from './CopyField.vue';
import ModalWindow from './ModalWindow.vue';
import Notice from './Notice.vue';
import ProgressBar from './ProgressBar.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

/** Takes a server to XeroHost: the account, which server there, and the way. */
const props = defineProps<{ server: ServerRecord }>();
const emit = defineEmits<{ close: [] }>();
const id = useId();

const servers = ref<HostedServer[] | null>(null);
const loading = ref(true);
const error = ref('');
const key = ref('');
const chosen = ref('');
const target = computed(() => servers.value?.find((one) => one.id === chosen.value));
const move = computed(() => moves.value[props.server.id]);
const { step, percent } = useProgress(() => props.server.id);

function show(list: HostedServer[] | null) {
  servers.value = list;
  chosen.value = list?.length === 1 ? (list[0]?.id ?? '') : '';
}

async function ask(action: () => Promise<HostedServer[] | null>) {
  loading.value = true;
  error.value = '';
  try {
    show(await action());
    key.value = '';
  } catch (e) {
    error.value = api.errorMessage(e);
  } finally {
    loading.value = false;
  }
}
const load = () => ask(api.hostingServers);
const connect = () => key.value.trim() && ask(() => api.hostingConnect(key.value));
onMounted(load);

async function disconnect() {
  if (!(await run(() => api.hostingDisconnect()))) return;
  error.value = '';
  show(null);
}

async function start() {
  if (!target.value) return;
  const there = target.value;
  const { confirmed } = await confirm({
    title: t('hosting.confirmTitle', { name: there.name }),
    text: t('hosting.confirmText'),
    confirmLabel: t('hosting.move'),
  });
  if (confirmed) void moveToXeroHost(props.server.id, there);
}

const size = (mb: number) => (mb ? formatSize(mb * 1024 * 1024) : t('hosting.unlimited'));
</script>

<template>
  <ModalWindow :title="t('hosting.title')" @close="emit('close')">
    <template #icon>
      <svg :viewBox="`0 0 ${MARK_WIDTH} ${MARK_HEIGHT}`" :width="MARK_WIDTH" :height="MARK_HEIGHT" class="shrink-0" shape-rendering="crispEdges" aria-hidden="true">
        <path fill="#ff0000" :d="MARK_PATH" />
      </svg>
    </template>
    <div class="min-h-0 flex-1 overflow-y-auto px-6 py-5">
      <template v-if="move?.state === 'moving'">
        <p class="m-0 text-lg font-semibold text-contrast">{{ t('hosting.uploading', { name: move.target.name }) }}</p>
        <p class="m-0 mb-3 mt-1 text-secondary" aria-live="polite">{{ step || t('common.loading') }}</p>
        <ProgressBar :percent="percent" :label="t('hosting.title')" />
        <p class="m-0 mt-4 text-secondary">{{ t('hosting.leave') }}</p>
        <Button v-if="percent !== null" class="mt-5" @click="run(() => api.hostingCancel(server.id))">{{ t('common.cancel') }}</Button>
      </template>

      <template v-else-if="move?.state === 'done'">
        <p class="m-0 text-lg font-semibold text-contrast">{{ t('hosting.done') }}</p>
        <p class="m-0 mb-3 mt-1 text-secondary">{{ t('hosting.doneText') }}</p>
        <CopyField :value="move.target.address" primary />
        <Notice class="mt-4">{{ t('hosting.doneLocal') }}</Notice>
        <Button class="mt-5" @click="run(() => api.openLink('xerohostPanel'))">{{ t('hosting.panel') }}</Button>
      </template>

      <template v-else>
        <p class="m-0 leading-relaxed text-secondary">{{ t('hosting.text') }}</p>
        <Notice v-if="error || move?.error" kind="error" class="mt-4">
          {{ error || move?.error }}
          <template v-if="error && !key" #actions><Button @click="load">{{ t('common.retry') }}</Button></template>
        </Notice>
        <p v-if="loading && !key" class="text-secondary" aria-live="polite">{{ t('common.loading') }}</p>

        <form v-else-if="!servers" class="mt-5" novalidate @submit.prevent="connect">
          <h3 class="m-0 text-base font-semibold text-contrast">{{ t('hosting.keyTitle') }}</h3>
          <p class="m-0 mt-1 leading-relaxed text-secondary">{{ t('hosting.keyText') }}</p>
          <Button class="mt-3" @click="run(() => api.openLink('xerohostKey'))">{{ t('hosting.makeKey') }}</Button>
          <label :for="id" class="field-label mt-5 block">{{ t('hosting.key') }}</label>
          <div class="mt-1.5 flex flex-wrap items-center gap-3">
            <Input :id="id" v-model="key" type="password" wrapper-class="min-w-64 flex-1" autocomplete="off" :spellcheck="false" placeholder="ptlc_…" />
            <Button type="colored" native-type="submit" :disabled="!key.trim()" :loading="loading">{{ t('hosting.connect') }}</Button>
          </div>
          <button v-if="error" type="button" class="link mt-4" @click="disconnect">{{ t('hosting.disconnect') }}</button>
        </form>

        <template v-else>
          <Notice v-if="!servers.length" class="mt-5">
            {{ t('hosting.none') }}
            <template #actions>
              <Button @click="run(() => api.openLink('xerohost'))">{{ t('hosting.plans') }}</Button>
            </template>
          </Notice>
          <fieldset v-else class="m-0 mt-5 min-w-0 border-0 p-0">
            <legend class="p-0 text-base font-semibold text-contrast">{{ t('hosting.choose') }}</legend>
            <label v-for="one in servers" :key="one.id" class="choice mt-2.5 block">
              <input v-model="chosen" type="radio" :name="id" :value="one.id" class="sr-only" />
              <span class="flex items-center gap-3">
                <span class="choice-mark shrink-0" aria-hidden="true" />
                <span class="min-w-0 flex-1">
                  <span class="block break-words font-semibold text-contrast">{{ one.name }}</span>
                  <span class="block break-words text-sm text-secondary">
                    {{ [one.software, one.address].filter(Boolean).join(' · ') }}
                  </span>
                  <span class="block text-sm text-secondary">{{ t('hosting.specs', { memory: size(one.memoryMb), disk: size(one.diskMb) }) }}</span>
                </span>
              </span>
            </label>
            <Notice class="mt-4">{{ t('hosting.safe') }}</Notice>
          </fieldset>
          <div class="mt-5 flex flex-wrap items-center gap-4">
            <Button v-if="servers.length" type="colored" :disabled="!target" @click="start">{{ t('hosting.move') }}</Button>
            <button type="button" class="link" @click="disconnect">{{ t('hosting.disconnect') }}</button>
          </div>
        </template>
      </template>
    </div>
  </ModalWindow>
</template>

<style scoped>
.link {
  border: 0;
  background: none;
  padding: 0.25rem 0;
  color: var(--color-secondary);
  font-size: 0.875rem;
  text-decoration: underline;
  cursor: pointer;
}
</style>
