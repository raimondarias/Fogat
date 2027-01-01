<script setup lang="ts">
import { computed, ref, watch } from 'vue';

import SaveBar from '../../components/SaveBar.vue';
import Switch from '../../components/Switch.vue';
import { run } from '../../feedback';
import { inside } from '../../here';
import { formatSize, s, t } from '../../i18n';
import { ask, link, type Preset, type Server, type Startup, type StartupInfo } from '../../link';
import { useAnswer } from './load';
import Waiting from './Waiting.vue';

const props = defineProps<{ server: Server }>();
const { data, failed, load } = useAnswer<StartupInfo>(() => ({ do: 'startup', server: props.server.id }));
/** Sleeping needs a server that speaks Java Edition. */
const bedrock = computed(() => props.server.kind.toLowerCase().includes('bedrock'));
/** Bedrock's server and Soulshale have no Java nor memory to choose. */
const native = computed(() => bedrock.value || ['Soulshale', 'Horizon'].includes(props.server.kind));

const pick = ({ ramMb, preset, cpuCores, reserveRam, autoStart, restartOnCrash, sleepAfter }: Startup): Startup => ({
  ramMb,
  preset,
  cpuCores,
  reserveRam,
  autoStart,
  restartOnCrash,
  sleepAfter,
});
const form = ref<Startup | null>(null);
const saved = ref('');
const dirty = computed(() => form.value !== null && JSON.stringify(form.value) !== saved.value);
watch(data, (now) => {
  if (!now || dirty.value) return;
  form.value = pick(now);
  saved.value = JSON.stringify(form.value);
});

const megabytes = (mb: number) => formatSize(mb * 1024 ** 2);
const sizes = computed(() => {
  const most = data.value?.totalMb ?? 16 * 1024 + 1;
  const usual = [1, 2, 3, 4, 6, 8, 12, 16, 24, 32, 48, 64].map((gb) => gb * 1024).filter((mb) => mb < most);
  return [...new Set([...usual, data.value?.ramMb ?? 2048])].sort((a, b) => a - b);
});
const tooMuch = computed(() => data.value?.totalMb && form.value && form.value.ramMb > data.value.totalMb * 0.75);
const cores = computed(() => Array.from({ length: Math.max((data.value?.cores ?? 1) - 1, data.value?.cpuCores ?? 0) }, (_, i) => i + 1));
const pauses = computed(() => [...new Set([5, 10, 15, 30, 60, data.value?.sleepAfter || 10])].sort((a, b) => a - b));
const plural = (key: string, count: number) => s(`${key}.${count === 1 ? 'one' : 'other'}`, { count });
const presets = computed(() => {
  const all: Preset[] = ['none', 'g1', 'players', 'mods', 'modpack', 'zgc', 'memory', 'worldgen'];
  // Nobody plays in the phone that has the server.
  if (!inside.value) all.splice(-1, 0, 'shared');
  // Written on the PC: here it can only be chosen again.
  return data.value?.hasCustom || data.value?.preset === 'custom' ? [...all, 'custom' as const] : all;
});

const saving = ref(false);
async function save() {
  if (!form.value) return;
  saving.value = true;
  // Players read them in the language of whoever turned it on.
  const sleepTexts: [string, string, string] | null = form.value.sleepAfter ? [s('sleep.list'), s('sleep.waking'), s('sleep.denied')] : null;
  const next = { ...form.value };
  if (await run(() => ask({ do: 'saveStartup', server: props.server.id, startup: { ...next, sleepTexts } }), t('save.done'))) saved.value = JSON.stringify(next);
  saving.value = false;
}
function undo() {
  form.value = JSON.parse(saved.value) as Startup;
}
</script>

<template>
  <Waiting v-if="!form" :failed="failed" @retry="load" />
  <div v-else class="stack">
    <p v-if="server.running" class="card">{{ s('startup.nextStart') }}</p>
    <template v-if="!native">
      <section class="card stack">
        <div>
          <label for="ram" class="label">{{ s('create.ram') }}</label>
          <select id="ram" v-model="form.ramMb" class="field">
            <option v-for="mb in sizes" :key="mb" :value="mb">{{ megabytes(mb) }}</option>
          </select>
          <p v-if="tooMuch" class="small warn">{{ s('ram.tooMuch', { total: megabytes(data?.totalMb ?? 0) }) }}</p>
        </div>
        <div>
          <label for="cpu" class="label">{{ s('startup.cpu') }}</label>
          <select id="cpu" v-model="form.cpuCores" class="field">
            <option :value="null">{{ inside ? s('metrics.noLimit') : s('startup.cpuAll', { count: data?.cores ?? '?' }) }}</option>
            <option v-for="count in cores" :key="count" :value="count">{{ plural('startup.cpuCores', count) }}</option>
          </select>
        </div>
        <label class="row">
          <span class="grow"><span class="strong">{{ s('startup.reserve') }}</span><span v-if="!inside" class="soft small hint">{{ s('startup.reserveHint') }}</span></span>
          <Switch v-model="form.reserveRam" />
        </label>
      </section>
      <fieldset class="presets">
        <legend>{{ s('startup.preset') }}</legend>
        <div class="list">
          <label v-for="preset in presets" :key="preset" class="item row preset">
            <input v-model="form.preset" type="radio" name="preset" :value="preset" />
            <span class="grow">
              <span class="strong">{{ s(preset === 'memory' ? 'startup.memoryPreset' : `startup.${preset}`) }}</span>
              <span class="soft small hint">{{ s(`startup.${preset}Text`) }}</span>
            </span>
          </label>
        </div>
        <p v-if="!inside" class="soft small">{{ t('manage.onPc') }}</p>
      </fieldset>
    </template>
    <section class="card stack">
      <h2>{{ s('startup.auto') }}</h2>
      <label class="row">
        <span class="grow"><span class="strong">{{ s('startup.autoStart') }}</span><span class="soft small hint">{{ s('startup.autoStartHint') }}</span></span>
        <Switch v-model="form.autoStart" />
      </label>
      <label class="row">
        <span class="grow"><span class="strong">{{ s('startup.restart') }}</span><span class="soft small hint">{{ s('startup.restartHint') }}</span></span>
        <Switch v-model="form.restartOnCrash" />
      </label>
      <div v-if="!bedrock">
        <label for="sleep" class="label">{{ s('sleep.title') }}</label>
        <select id="sleep" v-model="form.sleepAfter" class="field">
          <option :value="0">{{ s('sleep.never') }}</option>
          <option v-for="minutes in pauses" :key="minutes" :value="minutes">{{ plural('sleep.after', minutes) }}</option>
        </select>
        <p class="soft small hint">{{ s('sleep.hint') }}</p>
      </div>
    </section>
    <SaveBar :shown="dirty" :saving="saving" :disabled="link.phase !== 'online'" @save="save" @undo="undo" />
  </div>
</template>

<style scoped>
.label {
  display: block;
  margin-bottom: 0.5rem;
  color: var(--strong);
  font-weight: 500;
}
.strong {
  display: block;
  color: var(--strong);
}
.hint {
  display: block;
  margin-top: 0.125rem;
}
p.hint,
.warn {
  margin-top: 0.5rem;
}
.warn {
  color: var(--warn);
}
.presets {
  display: flex;
  flex-direction: column;
  gap: 0.625rem;
  min-width: 0;
  margin: 0.5rem 0 0;
  padding: 0;
  border: 0;
}
legend {
  margin-bottom: 0.625rem;
  padding: 0;
  color: var(--strong);
  font-size: 1.0625rem;
  font-weight: 600;
}
.preset {
  transition: background-color 0.2s;
}
.preset + .preset {
  border-top: 1px solid var(--line);
}
.preset:has(:checked) {
  background: var(--raised);
}
.preset input {
  flex-shrink: 0;
  width: 1.25rem;
  height: 1.25rem;
  margin: 0;
  accent-color: var(--brand);
}
</style>
