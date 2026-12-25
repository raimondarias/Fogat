<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue';

import * as api from '../api';
import { run, useServer } from '../composables/servers';
import { runTask, useProgress, withBackup } from '../composables/tasks';
import { t, tBackend } from '../i18n';
import CopyField from './CopyField.vue';
import Notice from './Notice.vue';
import Switch from './Switch.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

/** Lets Bedrock players into a Java server, with Geyser and Floodgate. */
const props = defineProps<{ serverId: number; lanIp: string | null }>();
const { state } = useServer(() => props.serverId);
const { step, percent } = useProgress(() => props.serverId);

const status = ref<api.BedrockStatus | null>(null);
const working = ref(false);
const locked = computed(() => working.value || Boolean(state.value?.running || state.value?.busy));

const load = () => run(async () => (status.value = await api.bedrockStatus(props.serverId)));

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
        {{ withBackup(t('bedrock.installs')) }}
      </p>
      <template v-if="status.enabled">
        <template v-if="lanIp && status.port">
          <h3 class="m-0 mb-2 mt-5 text-sm font-semibold text-contrast">{{ t('bedrock.lan') }}</h3>
          <div class="flex flex-wrap gap-2">
            <CopyField :value="lanIp" />
            <CopyField :value="String(status.port)" />
          </div>
        </template>
        <Notice v-else-if="!status.port" kind="warning" class="mt-4">{{ t('bedrock.noPort') }}</Notice>
        <ul class="m-0 mt-4 list-disc pl-5 text-sm leading-relaxed text-secondary">
          <li>{{ t('bedrock.names') }}</li>
          <li>{{ t('bedrock.update') }}</li>
        </ul>
        <Button class="mt-4" :disabled="locked" @click="install('bedrock.updated')">{{ t('bedrock.updateNow') }}</Button>
      </template>
    </template>
  </section>
</template>
