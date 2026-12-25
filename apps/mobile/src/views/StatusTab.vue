<script setup lang="ts">
import { Copy, Play, RotateCw, Square } from 'lucide-vue-next';
import { computed, onMounted, onUnmounted, ref, watch } from 'vue';

import Spark from '../components/Spark.vue';
import { confirm, run, toast } from '../feedback';
import { formatDate, formatSize, formatTime, t } from '../i18n';
import { ask, can, link, onWelcome, type Server, type Usage } from '../link';

const props = defineProps<{ server: Server }>();
type Power = 'start' | 'stop' | 'restart' | 'kill';
const doing = ref<Power | null>(null);
/** Asked to stop and still saving: only then can it be forced. */
const slow = ref(false);
const online = computed(() => link.phase === 'online');
const now = ref(Date.now() / 1000);

async function power(action: Power) {
  const who = props.server.players.length;
  if (action !== 'start') {
    const yes = await confirm({
      title: t(`power.${action}Title`),
      text: action === 'kill' ? t('power.killText') : who ? t('power.playing', { count: who }) : t('power.saved'),
      yes: t(`power.${action}`),
      danger: action === 'kill',
    });
    if (!yes) return;
  }
  doing.value = action;
  await run(async () => {
    const result = await ask({ do: 'power', server: props.server.id, action });
    if (action === 'stop') slow.value = result === false;
  });
  doing.value = null;
}
watch(() => props.server.running, (running) => running || (slow.value = false));

const samples = ref<Usage[]>([]);
async function load() {
  if (!props.server.running) return (samples.value = []);
  samples.value = (await ask({ do: 'usage', server: props.server.id }).catch(() => samples.value)) as Usage[];
}
watch(() => props.server.running, load);
let timer: ReturnType<typeof setInterval> | undefined;
const off = onWelcome(() => void load());
onMounted(() => {
  void load();
  timer = setInterval(() => {
    now.value = Date.now() / 1000;
    if (!document.hidden) void load();
  }, 4000);
});
onUnmounted(() => {
  clearInterval(timer);
  off();
});
const last = computed(() => samples.value.at(-1));
const limit = computed(() => props.server.memoryLimitMb ?? 0);
const top = computed(() => Math.max(limit.value, ...samples.value.map((s) => s.memoryMb), 1));

async function copy(text: string) {
  await run(() => navigator.clipboard.writeText(text));
  toast('plain', t('common.copied'));
}
</script>

<template>
  <div class="page stack">
    <p v-if="!server.installed" class="card">{{ t('power.install') }}</p>
    <p v-else-if="!server.eula && !server.running" class="card">{{ t('power.eula') }}</p>
    <p v-else-if="server.crashedAt && !server.running" class="card">{{ t('power.crashed', { date: formatDate(server.crashedAt * 1000) }) }}</p>

    <div v-if="can('moderate') && server.installed" class="controls">
      <button v-if="!server.running" type="button" class="button main wide" :disabled="!online || !server.eula || server.busy || doing !== null" @click="power('start')">
        <Play :size="20" aria-hidden="true" /> {{ doing === 'start' ? t('power.starting') : t('power.start') }}
      </button>
      <template v-else>
        <button type="button" class="button" :disabled="!online || server.busy || doing !== null" @click="power('stop')">
          <Square :size="18" aria-hidden="true" /> {{ doing === 'stop' ? t('power.stopping') : t('power.stop') }}
        </button>
        <button type="button" class="button" :disabled="!online || server.busy || !server.ready || doing !== null" @click="power('restart')">
          <RotateCw :size="18" aria-hidden="true" /> {{ doing === 'restart' ? t('power.restarting') : t('power.restart') }}
        </button>
      </template>
    </div>
    <section v-if="slow && server.running" class="card stack" role="status">
      <p>{{ t('power.slow') }}</p>
      <button v-if="can('admin')" type="button" class="button danger" :disabled="!online" @click="power('kill')">{{ t('power.kill') }}</button>
    </section>

    <div v-if="server.running" class="tiles">
      <section class="card">
        <h2 class="soft small">{{ t('usage.cpu') }}</h2>
        <p class="value">{{ last ? `${Math.round(last.cpu)} %` : '–' }}</p>
        <Spark :values="samples.map((s) => s.cpu)" :top="100" />
      </section>
      <section class="card">
        <h2 class="soft small">{{ t('usage.memory') }}</h2>
        <p class="value">{{ last ? formatSize(last.memoryMb * 1024 ** 2) : '–' }}</p>
        <Spark :values="samples.map((s) => s.memoryMb)" :top="top" />
      </section>
    </div>

    <ul class="list">
      <li v-if="server.address">
        <button type="button" class="item row" @click="copy(server.address)">
          <span class="grow"><span class="soft small">{{ t('info.address') }}</span><br /><span class="cut">{{ server.address }}</span></span>
          <Copy :size="20" class="soft" :aria-label="t('common.copy')" />
        </button>
      </li>
      <li v-if="server.running" class="item row">
        <span class="grow soft">{{ t('tab.players') }}</span>
        {{ server.players.length }}<template v-if="server.maxPlayers"> / {{ server.maxPlayers }}</template>
      </li>
      <li v-if="server.running && server.startedAt" class="item row">
        <span class="grow soft">{{ t('info.uptime') }}</span>{{ formatTime(now - server.startedAt) }}
      </li>
      <li class="item row"><span class="grow soft">{{ t('info.version') }}</span>{{ server.kind }} {{ server.version }}</li>
    </ul>
  </div>
</template>

<style scoped>
.controls,
.tiles {
  display: flex;
  gap: 0.75rem;
}
.controls > *,
.tiles > * {
  flex: 1;
  min-width: 0;
}
.value {
  color: var(--strong);
  font-size: 1.5rem;
  font-weight: 600;
  font-variant-numeric: tabular-nums;
}
</style>
