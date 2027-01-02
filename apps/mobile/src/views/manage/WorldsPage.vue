<script setup lang="ts">
import { ChevronRight, Globe, LoaderCircle } from 'lucide-vue-next';
import { computed, ref, watch } from 'vue';

import { isBedrock } from '../../kinds';
import PickFiles from '../../components/PickFiles.vue';
import { confirm, run } from '../../feedback';
import { inside, native } from '../../here';
import { formatDate, formatSize, s } from '../../i18n';
import { ask, link, mustStop, type Server, type World } from '../../link';
import { useAnswer } from './load';
import StopFirst from './StopFirst.vue';
import Waiting from './Waiting.vue';
import WorldSheet from './WorldSheet.vue';

const props = defineProps<{ server: Server }>();
const { data, failed, load } = useAnswer<World[]>(() => ({ do: 'worlds', server: props.server.id }));
// The server creates its world on its first start, and the PC may change them.
watch([() => props.server.running, () => props.server.busy], () => void load());

const bedrock = computed(() => isBedrock(props.server.kind));
const stopText = computed(() => s(bedrock.value ? 'worlds.stopBedrock' : 'worlds.stopFirst'));
const working = ref<string | null>(null);
const locked = computed(() => mustStop(props.server) || props.server.busy || working.value !== null || link.phase !== 'online');
const chosen = ref('');
const world = computed(() => data.value?.find((one) => one.name === chosen.value));
const details = (one: World) =>
  [formatSize(one.sizeBytes), one.modified && formatDate(one.modified), one.version && `Minecraft ${one.version}`].filter(Boolean).join(' · ');

async function act(name: string, work: () => Promise<unknown>, done: string) {
  working.value = name;
  await run(work, done);
  await load();
  working.value = null;
}
async function use({ name }: World) {
  chosen.value = '';
  const yes = await confirm({ title: name, text: s('worlds.activated', { name }), yes: s('worlds.use') });
  if (yes) await act(name, () => ask({ do: 'useWorld', server: props.server.id, world: name }), s('worlds.activated', { name }));
}
async function remove({ name, active }: World) {
  chosen.value = '';
  const yes = await confirm({ title: s('worlds.deleteTitle', { name }), text: s(active ? 'worlds.deleteActive' : 'worlds.deleteText'), yes: s('worlds.delete'), danger: true });
  if (yes) await act(name, () => ask({ do: 'deleteWorld', server: props.server.id, world: name }), s('worlds.deleted', { name }));
}
/** The first one is used at once; another only when the person says so. */
const add = ([path]: string[]) => native('install_world', { serverId: props.server.id, path, activate: !data.value?.length }).finally(load);
</script>

<template>
  <Waiting v-if="!data" :failed="failed" @retry="load" />
  <div v-else class="stack">
    <StopFirst :server="server" :text="stopText" />
    <PickFiles v-if="inside" one :label="s(bedrock ? 'worlds.fromMcworld' : 'worlds.fromZip')" :disabled="locked" :use="add" :done="() => s('worlds.installed')" />
    <section v-if="!data.length" class="stack">
      <h2>{{ s('worlds.emptyTitle') }}</h2>
      <p class="soft">{{ s('worlds.emptyText') }}</p>
    </section>
    <ul v-else class="stack">
      <li v-for="one in data" :key="one.name">
        <button type="button" class="card row world" @click="chosen = one.name">
          <LoaderCircle v-if="working === one.name" :size="20" class="spin brand" aria-hidden="true" />
          <Globe v-else :size="20" class="brand" aria-hidden="true" />
          <span class="grow">
            <span class="name" dir="auto">{{ one.name }}</span>
            <span v-if="one.active" class="tag used">{{ s('worlds.inUse') }}</span>
            <span class="soft small line">{{ details(one) }}</span>
          </span>
          <ChevronRight :size="18" class="soft flip" aria-hidden="true" />
        </button>
      </li>
    </ul>
    <Transition name="sheet" appear>
      <WorldSheet v-if="world" :server="server.id" :world="world" :datapacks="!bedrock" :locked="locked" :stop-text="stopText" :must-stop="mustStop(server)" @use="use(world)" @remove="remove(world)" @close="chosen = ''" />
    </Transition>
  </div>
</template>

<style scoped>
.world {
  width: 100%;
  text-align: start;
}
.brand {
  color: var(--brand);
}
.name {
  display: block;
  color: var(--strong);
  font-weight: 500;
  overflow-wrap: anywhere;
}
.line {
  display: block;
}
.used {
  display: inline-block;
  color: var(--good);
}
</style>
