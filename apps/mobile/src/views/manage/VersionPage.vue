<script setup lang="ts">
import { LoaderCircle } from 'lucide-vue-next';
import { computed, onMounted, ref, watch } from 'vue';

import Switch from '../../components/Switch.vue';
import { confirm, run } from '../../feedback';
import { native } from '../../here';
import { problem, s } from '../../i18n';
import { ask, type Server } from '../../link';
import SoftwareSheet, { type NewSoftware } from './SoftwareSheet.vue';
import Waiting from './Waiting.vue';

/** Another version of Minecraft for a server of this phone, or the same one again. */
const props = defineProps<{ server: Server }>();
const versions = ref<string[] | null>(null);
const failed = ref('');
const version = ref('');
const keep = ref(true);
const working = ref(false);
const locked = computed(() => working.value || props.server.busy);
/** Newest first. One that is no longer offered counts as the newest. */
const older = computed(() => (versions.value?.indexOf(version.value) ?? 0) > (versions.value?.indexOf(props.server.version) ?? 0));

async function load() {
  failed.value = '';
  try {
    const all = (await ask({ do: 'gameVersions', kind: props.server.kind })) as string[];
    versions.value = all.includes(props.server.version) ? all : [props.server.version, ...all];
    version.value = props.server.version;
  } catch (error) {
    failed.value = problem(error);
  }
}
onMounted(load);
watch(() => props.server.version, load);

const withRestart = (text: string) => (props.server.running ? `${text} ${s('running.restarts')}` : text);
async function change() {
  const to = version.value;
  const yes = await confirm({ title: s('version.title', { version: to }), text: withRestart(s(older.value ? 'version.older' : 'version.newer')), yes: s('version.button'), danger: older.value });
  if (!yes) return;
  working.value = true;
  await run(() => native('change_version', { serverId: props.server.id, version: to, keepBackup: keep.value }), `${props.server.kind} ${to}`);
  working.value = false;
}
async function again() {
  const { kind, version: now } = props.server;
  if (!(await confirm({ title: s('reinstall.title', { kind, version: now }), text: withRestart(s('reinstall.text')), yes: s('reinstall.button') }))) return;
  working.value = true;
  await run(() => native('reinstall_server', { serverId: props.server.id }), s('reinstall.done'));
  working.value = false;
}
const choosing = ref(false);
async function become(wanted: NewSoftware) {
  choosing.value = false;
  working.value = true;
  await run(() => native('change_software', { serverId: props.server.id, wanted }), s('software.done'));
  working.value = false;
}
</script>

<template>
  <Waiting v-if="!versions" :failed="failed" @retry="load" />
  <div v-else class="stack">
    <p class="soft">{{ s('version.text') }}</p>
    <form class="card stack" @submit.prevent="change">
      <select v-model="version" class="field" :aria-label="s('version.section')" :disabled="locked">
        <option v-for="one in versions" :key="one" :value="one">{{ one }}</option>
      </select>
      <label class="row"><span class="grow">{{ s('version.backup') }}</span><Switch v-model="keep" :disabled="locked" /></label>
      <p v-if="older" class="warn small">{{ s('version.older') }}</p>
      <button type="submit" class="button main wide" :disabled="locked || version === server.version">{{ s('version.button') }}</button>
    </form>
    <p v-if="locked" class="card row" role="status"><LoaderCircle :size="20" class="spin" aria-hidden="true" /><span class="grow">{{ server.progress ? problem(server.progress) : s('common.loading') }}</span></p>
    <button type="button" class="button wide" :disabled="locked" @click="again">{{ s('reinstall.button') }}</button>
    <button type="button" class="button wide" :disabled="locked" @click="choosing = true">{{ s('software.title') }}</button>
    <Transition name="sheet" appear><SoftwareSheet v-if="choosing" :server="server" @change="become" @close="choosing = false" /></Transition>
  </div>
</template>

<style scoped>
.warn {
  color: var(--warn);
}
</style>
