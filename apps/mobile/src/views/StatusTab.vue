<script setup lang="ts">
import { Check, Copy, RotateCw } from 'lucide-vue-next';
import { computed, onMounted, onUnmounted, ref, watch } from 'vue';

import Count from '../components/Count.vue';
import PowerButton from '../components/PowerButton.vue';
import SetupCard from '../components/SetupCard.vue';
import Spark from '../components/Spark.vue';
import { confirm, run } from '../feedback';
import { formatDate, formatSize, formatTime, t } from '../i18n';
import { ask, can, link, may, onWelcome, type Server, type Usage } from '../link';
import { buzz } from '../motion';
import { statusOf } from '../status';

const props = defineProps<{ server: Server }>();
type Power = 'start' | 'stop' | 'restart' | 'kill';
const doing = ref<Power | null>(null);
/** Asked to stop and still saving: only then can it be forced. */
const slow = ref(false);
const online = computed(() => link.phase === 'online');
const now = ref(Date.now() / 1000);
/** Something is missing before it can be started, and from here it can be done. */
const setup = computed(() => {
  const { installed, problem, eula, running } = props.server;
  return link.features >= 3 && (!installed || !!problem || (!eula && !running));
});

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
  buzz(14);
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

const copied = ref(false);
async function copy(text: string) {
  if (!(await run(() => navigator.clipboard.writeText(text)))) return;
  buzz();
  copied.value = true;
  setTimeout(() => (copied.value = false), 1800);
}

const look = computed(() => (doing.value ? 'wait' : statusOf(props.server).look));
const label = computed(() => {
  if (props.server.running) return doing.value === 'stop' ? t('power.stopping') : doing.value === 'restart' ? t('power.restarting') : t('power.stop');
  return doing.value === 'start' ? t('power.starting') : t('power.start');
});
</script>

<template>
  <div class="page stack arrive">
    <SetupCard v-if="setup" :server="server" />
    <p v-else-if="!server.installed" class="card">{{ t(link.guest ? 'guest.install' : 'power.install') }}</p>
    <p v-else-if="!server.eula && !server.running" class="card">{{ t(link.guest ? 'guest.eula' : 'power.eula') }}</p>
    <p v-else-if="server.crashedAt && !server.running" class="card">{{ t('power.crashed', { date: formatDate(server.crashedAt * 1000) }) }}</p>

    <div v-if="may(server.id, 'power') && server.installed" class="controls">
      <button v-if="server.running" type="button" class="side" :disabled="!online || server.busy || !server.ready || doing !== null" @click="power('restart')">
        <span class="round"><RotateCw :size="22" :class="doing === 'restart' ? 'spin' : ''" aria-hidden="true" /></span>
        {{ t('power.restart') }}
      </button>
      <PowerButton
        class="middle"
        :look="look"
        :running="server.running"
        :label="label"
        :disabled="!online || server.busy || doing !== null || (!server.running && !server.eula)"
        @press="power(server.running ? 'stop' : 'start')"
      />
      <button v-if="server.address" type="button" class="side last" @click="copy(server.address)">
        <span class="round" :class="{ copied }"><Transition name="swap" mode="out-in"><Check v-if="copied" :size="22" aria-hidden="true" /><Copy v-else :size="22" aria-hidden="true" /></Transition></span>
        <span><span class="sr">{{ t('common.copy') }} </span><span aria-live="polite">{{ copied ? t('common.copied') : t('info.address') }}</span></span>
      </button>
    </div>
    <section v-if="slow && server.running" class="card stack" role="status">
      <p>{{ t('power.slow') }}</p>
      <button v-if="link.guest || can('admin')" type="button" class="button danger" :disabled="!online" @click="power('kill')">{{ t('power.kill') }}</button>
    </section>

    <div v-if="server.running" class="tiles">
      <section class="card tile">
        <h2 class="soft small">{{ t('usage.cpu') }}</h2>
        <p class="value"><Count v-if="last" :value="last.cpu" :format="(v) => `${Math.round(v)} %`" /><template v-else>–</template></p>
        <Spark class="graph" :values="samples.map((s) => s.cpu)" :top="100" />
      </section>
      <section class="card tile">
        <h2 class="soft small">{{ t('usage.memory') }}</h2>
        <p class="value"><Count v-if="last" :value="last.memoryMb" :format="(v) => formatSize(v * 1024 ** 2)" /><template v-else>–</template></p>
        <Spark class="graph" :values="samples.map((s) => s.memoryMb)" :top="top" />
      </section>
    </div>

    <ul class="list">
      <li v-if="server.address">
        <button type="button" class="item row" @click="copy(server.address)">
          <span class="grow"><span class="soft small">{{ t('info.address') }}</span><br /><bdi class="cut">{{ server.address }}</bdi></span>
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
.controls {
  display: grid;
  grid-template-columns: 1fr auto 1fr;
  align-items: center;
  gap: 0.75rem;
  padding: 0.75rem 0 0.5rem;
}
.middle {
  grid-column: 2;
}
.side {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 0.5rem;
  grid-column: 1;
  grid-row: 1;
  color: var(--text);
  font-size: 0.875rem;
}
.last {
  grid-column: 3;
}
.side:disabled {
  opacity: 0.45;
}
.round {
  display: grid;
  place-items: center;
  width: 3.5rem;
  height: 3.5rem;
  border: 1px solid var(--line);
  border-radius: 50%;
  background: var(--card);
  color: var(--strong);
  transition: transform 0.4s var(--spring), color 0.25s;
}
.side:active:not(:disabled) .round {
  transform: scale(0.88);
  transition-duration: 0.08s;
}
.copied {
  color: var(--good);
}
.swap-enter-active,
.swap-leave-active {
  transition: transform 0.25s var(--spring), opacity 0.12s;
}
.swap-enter-from,
.swap-leave-to {
  opacity: 0;
  transform: scale(0.4);
}
.tiles {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 0.75rem;
}
.tile {
  min-width: 0;
  padding: 0.875rem 0 0;
  overflow: hidden;
}
.tile > :not(.graph) {
  padding: 0 1rem;
}
.graph {
  margin-top: 0.5rem;
}
.value {
  color: var(--strong);
  font-size: 1.625rem;
  font-weight: 600;
  font-variant-numeric: tabular-nums;
}
</style>
