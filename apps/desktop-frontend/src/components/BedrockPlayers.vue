<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue';

import * as api from '../api';
import { run, useServer } from '../composables/servers';
import { runTask, useProgress } from '../composables/tasks';
import { t, tBackend } from '../i18n';
import BedrockAddress from './BedrockAddress.vue';
import Notice from './Notice.vue';
import Switch from './Switch.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

/** Lets Bedrock players into a Java server, with Geyser and Floodgate. */
const props = defineProps<{ serverId: number; address: string | null; lanIp: string | null }>();
const port = defineModel<number | null>('port', { default: null });

/** Every address of the network takes Bedrock players here. */
const PUBLIC_PORT = 19132;
const { state } = useServer(() => props.serverId);
const { step, percent } = useProgress(() => props.serverId);

const status = ref<api.BedrockStatus | null>(null);
const working = ref(false);
const locked = computed(() => working.value || Boolean(state.value?.running || state.value?.busy));

/** What is known about newer versions. */
const news = ref<'checking' | 'latest' | 'available' | 'failed'>('checking');
const canUpdate = computed(() => news.value === 'available' || !status.value?.port);
const newsText = computed(
  () =>
    ({
      checking: t('bedrock.checking'),
      latest: t('bedrock.updated'),
      available: t('bedrock.newVersion'),
      failed: t('bedrock.checkFailed'),
    })[news.value],
);

async function check() {
  const id = props.serverId;
  news.value = 'checking';
  const found = await api.bedrockHasUpdate(id).then(
    (yes) => (yes ? ('available' as const) : ('latest' as const)),
    () => 'failed' as const,
  );
  if (id === props.serverId) news.value = found;
}

async function load() {
  await run(async () => {
    status.value = await api.bedrockStatus(props.serverId);
    port.value = status.value.enabled ? status.value.port : null;
  });
  if (status.value?.enabled) void check();
}

async function install(done: 'bedrock.ready' | 'bedrock.updated') {
  working.value = true;
  await runTask({ serverId: props.serverId, title: t('bedrock.title'), done: () => t(done) }, () =>
    api.bedrockEnable(props.serverId),
  );
  await load();
  working.value = false;
}

async function toggle(on: boolean) {
  if (on) return install('bedrock.ready');
  working.value = true;
  await run(() => api.bedrockDisable(props.serverId));
  await load();
  working.value = false;
}

onMounted(load);
watch(() => props.serverId, load);
</script>

<template>
  <section v-if="status" class="panel mt-4">
    <template v-if="status.problem && !status.enabled">
      <h2 class="panel-title">{{ t('bedrock.title') }}</h2>
      <p class="m-0 mt-1 leading-relaxed text-secondary">{{ tBackend(status.problem) }}</p>
    </template>
    <template v-else>
      <Switch
        :model-value="status.enabled"
        :label="t('bedrock.title')"
        :hint="t('bedrock.text')"
        :disabled="locked"
        @update:model-value="toggle"
      />
      <p v-if="working && step" class="m-0 mt-3 text-sm text-secondary" aria-live="polite">
        {{ step }}<template v-if="percent !== null"> {{ percent }} %</template>
      </p>
      <Notice v-else-if="state?.running" class="mt-4">{{ t('bedrock.stopFirst') }}</Notice>
      <p v-else-if="!status.enabled" class="m-0 mt-3 text-sm leading-relaxed text-secondary">
        {{ t('bedrock.installs') }}
      </p>
      <template v-if="status.enabled">
        <template v-if="status.port && (address || lanIp)">
          <BedrockAddress v-if="address" class="mt-5" :host="address" :port="PUBLIC_PORT" />
          <BedrockAddress v-else-if="lanIp" class="mt-5" :host="lanIp" :port="status.port" />
          <p class="field-hint">{{ t(address ? 'bedrock.howTo' : 'bedrock.onlyLan') }}</p>
        </template>
        <Notice v-else-if="!status.port" kind="warning" class="mt-4">{{ t('bedrock.noPort') }}</Notice>
        <ul class="m-0 mt-4 list-disc pl-5 text-sm leading-relaxed text-secondary">
          <li>{{ t('bedrock.names') }}</li>
          <li>{{ t('bedrock.update') }}</li>
        </ul>
        <div class="mt-4 flex flex-wrap items-center gap-3">
          <Button v-if="news === 'failed' && status.port" @click="check">{{ t('common.retry') }}</Button>
          <Button
            v-else
            :type="canUpdate ? 'colored' : 'base'"
            :disabled="locked || !canUpdate"
            @click="install('bedrock.updated')"
          >
            {{ t('bedrock.updateNow') }}
          </Button>
          <span class="text-sm text-secondary" aria-live="polite">{{ newsText }}</span>
        </div>
      </template>
    </template>
  </section>
</template>
