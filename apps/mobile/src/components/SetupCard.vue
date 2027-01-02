<script setup lang="ts">
import { LoaderCircle } from 'lucide-vue-next';
import { computed, ref } from 'vue';

import { isMojangs } from '../kinds';
import { run } from '../feedback';
import { problem, t } from '../i18n';
import { ask, can, link, type Server } from '../link';
import Eula from './Eula.vue';
import Installing from './Installing.vue';

/** What is missing before a server can be started. */
const props = defineProps<{ server: Server }>();
const bedrock = computed(() => isMojangs(props.server.kind));
const installing = computed(() => !props.server.installed && props.server.busy);
const accepted = ref(false);
const working = ref(false);
const blocked = computed(() => working.value || props.server.busy || link.phase !== 'online');

async function act(work: () => Promise<unknown>) {
  working.value = true;
  await run(work);
  working.value = false;
}
/** Bedrock's licence comes before its download. */
const retry = () => act(() => ask({ do: 'installServer', server: props.server.id, eula: bedrock.value && !props.server.eula && accepted.value }));
const acceptAndStart = () =>
  act(async () => {
    await ask({ do: 'acceptEula', server: props.server.id });
    await ask({ do: 'power', server: props.server.id, action: 'start' });
  });
</script>

<template>
  <section v-if="installing" class="card stack" role="status">
    <h2>{{ t('status.installing') }}</h2>
    <Installing :progress="server.progress" />
  </section>
  <template v-else>
    <section v-if="server.problem || !server.installed" class="card stack">
      <p v-if="server.problem" class="wrong" role="alert">{{ problem(server.problem) }}</p>
      <p v-else>{{ t(can('admin') ? 'setup.unfinished' : link.guest ? 'guest.install' : 'power.install') }}</p>
      <template v-if="!server.installed && can('admin')">
        <Eula v-if="bedrock && !server.eula" v-model="accepted" bedrock />
        <button type="button" class="button main" :disabled="blocked || (bedrock && !server.eula && !accepted)" @click="retry">
          <LoaderCircle v-if="working" class="spin" :size="20" aria-hidden="true" />{{ t(server.problem ? 'common.retry' : 'setup.install') }}
        </button>
      </template>
    </section>
    <section v-if="server.installed && !server.eula && !server.running" class="card stack">
      <template v-if="can('admin')">
        <Eula v-model="accepted" :bedrock="bedrock" />
        <button type="button" class="button main" :disabled="blocked || !accepted" @click="acceptAndStart">
          <LoaderCircle v-if="working" class="spin" :size="20" aria-hidden="true" />{{ t('setup.acceptStart') }}
        </button>
      </template>
      <p v-else>{{ t(link.guest ? 'guest.eula' : 'power.eula') }}</p>
    </section>
  </template>
</template>

<style scoped>
.wrong {
  color: var(--bad);
  overflow-wrap: anywhere;
}
</style>
