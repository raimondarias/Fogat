<script setup lang="ts">
import { ArrowLeft, ChevronRight, LoaderCircle } from 'lucide-vue-next';
import { computed, nextTick, ref, watch } from 'vue';

import Eula from '../components/Eula.vue';
import GameFiles from '../components/GameFiles.vue';
import Scene from '../components/Scene.vue';
import Sheet from '../components/Sheet.vue';
import { run } from '../feedback';
import { inside } from '../here';
import { formatSize, loadSettingTexts, locale, problem, s, t } from '../i18n';
import { ask, link, type Creating } from '../link';
import { useAnswer } from './manage/load';
import Waiting from './manage/Waiting.vue';

/** A new server: first its kind, then the rest. */
const emit = defineEmits<{ created: [id: number]; close: [] }>();
const { data, failed, load } = useAnswer<Creating>(() => ({ do: 'creating' }));
const ready = ref(false);
const textsFailed = ref('');
async function prepare() {
  textsFailed.value = '';
  try {
    await loadSettingTexts();
    ready.value = true;
  } catch (error) {
    textsFailed.value = problem(error);
  }
}
watch(locale, prepare, { immediate: true });

const kind = ref('');
const bedrock = computed(() => kind.value === 'Bedrock');
/** One program, no Java: no memory to choose. */
const native = computed(() => bedrock.value || ['Soulshale', 'Horizon'].includes(kind.value));
/** New engines whose rough edges are still being found. */
const isExperimental = (one: string) => ['Soulshale', 'Horizon', 'Arclight', 'Folia', 'Sponge'].includes(one);
/** A phone gets them from a PC first. */
const missing = computed(() => (kind.value === 'Horizon' && data.value?.gameFiles) || null);
async function arrived() {
  await load();
  await loadVersions();
}
const name = ref('');
const version = ref('');
const ramMb = ref(2048);
const eula = ref(false);
const versions = ref<string[] | null>(null);
const versionsFailed = ref('');
/** Only the versions of the latest kind count. */
let round = 0;
async function loadVersions() {
  const mine = ++round;
  [versions.value, versionsFailed.value, version.value] = [null, '', ''];
  try {
    const all = (await ask({ do: 'gameVersions', kind: kind.value })) as string[];
    if (mine !== round) return;
    versions.value = all.filter((one) => /^[\w.:-]+$/.test(one));
    version.value = versions.value[0] ?? '';
  } catch (error) {
    if (mine === round) versionsFailed.value = problem(error);
  }
}

const top = ref<HTMLElement>();
const scroll = () => void nextTick(() => top.value?.closest('dialog')?.scrollTo(0, 0));
function choose(one: string) {
  [kind.value, eula.value, ramMb.value] = [one, false, data.value?.suggestedMb ?? 2048];
  void loadVersions();
  scroll();
}
function back() {
  [kind.value, eula.value] = ['', false];
  scroll();
}

const sizes = computed(() => {
  const most = data.value?.totalMb ?? 16 * 1024;
  const usual = [1, 2, 3, 4, 6, 8, 12, 16, 24, 32, 48, 64].map((gb) => gb * 1024);
  return [...new Set([...usual, data.value?.suggestedMb ?? 2048])].filter((mb) => mb <= most).sort((a, b) => a - b);
});

const creating = ref(false);
const blocked = computed(() => creating.value || link.phase !== 'online' || !name.value.trim() || !version.value || (bedrock.value && !eula.value));
async function create() {
  if (blocked.value) return;
  creating.value = true;
  await run(async () => {
    const id = (await ask({ do: 'createServer', name: name.value.trim(), kind: kind.value, version: version.value, ramMb: ramMb.value, eula: eula.value })) as number;
    emit('created', id);
  });
  creating.value = false;
}
</script>

<template>
  <Sheet :title="!ready ? t('home.create') : kind ? s('create.detailsTitle', { kind }) : s('create.kindTitle')" tall @close="emit('close')">
    <Waiting v-if="!ready || !data" :failed="textsFailed || failed" @retry="textsFailed ? prepare() : load()" />
    <div v-else-if="!kind" ref="top" class="stack">
      <p class="soft">{{ s('create.kindHint') }}</p>
      <ul class="stack">
        <li v-for="one in data.kinds" :key="one">
          <button type="button" class="kind" :disabled="one === 'Bedrock' && data.bedrockProblem !== null" @click="choose(one)">
            <span class="scene"><Scene :of="one" /></span>
            <span class="row below">
              <span class="grow">
                <span class="title">{{ one }}<span v-if="isExperimental(one)" class="small badge">{{ s('create.experimental') }}</span></span>
                <span class="soft small line">{{ s(`kind.${one.toLowerCase()}`) }}</span>
                <span v-if="one === 'Bedrock' && data.bedrockProblem" class="small line warn">{{ problem(data.bedrockProblem) }}</span>
              </span>
              <ChevronRight :size="18" class="soft flip" aria-hidden="true" />
            </span>
          </button>
        </li>
      </ul>
    </div>
    <form v-else ref="top" class="stack" @submit.prevent="create">
      <button type="button" class="button start" :disabled="creating" @click="back"><ArrowLeft class="flip" :size="20" aria-hidden="true" />{{ s('create.changeKind') }}</button>
      <p v-if="kind === 'Soulshale'" class="card warn">{{ s('soulshale.notice') }}</p>
      <p v-if="kind === 'Horizon'" class="card warn">{{ inside ? t('horizon.phone') : s('horizon.notice') }}</p>
      <GameFiles v-if="missing" :name="missing" @done="arrived" />
      <template v-else>
      <div>
        <label for="new-name" class="label">{{ s('create.name') }}</label>
        <input id="new-name" v-model="name" class="field" type="text" maxlength="60" autocomplete="off" :placeholder="s('create.namePlaceholder')" />
      </div>
      <div>
        <label for="new-version" class="label">{{ s('create.version') }}</label>
        <div v-if="versionsFailed" class="stack">
          <p class="warn" role="alert">{{ versionsFailed }}</p>
          <button type="button" class="button" @click="loadVersions">{{ t('common.retry') }}</button>
        </div>
        <p v-else-if="!versions" class="row soft" role="status"><LoaderCircle class="spin" :size="20" aria-hidden="true" />{{ s('create.versionsLoading') }}</p>
        <select v-else id="new-version" v-model="version" class="field">
          <option v-for="one in versions" :key="one" :value="one">{{ one }}</option>
        </select>
        <p class="soft small hint">{{ s(bedrock ? 'create.versionBedrock' : 'create.versionHint') }}</p>
      </div>
      <div v-if="!native">
        <label for="new-ram" class="label">{{ s('create.ram') }}</label>
        <select id="new-ram" v-model="ramMb" class="field">
          <option v-for="mb in sizes" :key="mb" :value="mb">{{ formatSize(mb * 1024 ** 2) }}</option>
        </select>
        <p class="soft small hint">{{ s('create.ramHint') }}</p>
      </div>
      <Eula v-model="eula" :bedrock="bedrock" />
      <p v-if="!eula" class="soft small">{{ s(bedrock ? 'create.errorEula' : 'create.eulaHint') }}</p>
      <button type="submit" class="button main wide" :disabled="blocked">
        <LoaderCircle v-if="creating" class="spin" :size="20" aria-hidden="true" />{{ t(eula ? 'create.andStart' : 'create.only') }}
      </button>
      </template>
    </form>
  </Sheet>
</template>

<style scoped>
.kind {
  display: block;
  width: 100%;
  border: 1px solid var(--line);
  border-radius: 1.25rem;
  background: var(--card);
  overflow: hidden;
  text-align: start;
}
.kind:disabled .scene {
  opacity: 0.45;
}
.scene {
  display: block;
  height: 4rem;
}
.below {
  padding: 0.625rem 0.875rem 0.75rem;
}
.title {
  display: block;
  color: var(--strong);
  font-weight: 600;
}
.line {
  display: block;
}
.badge {
  margin-inline-start: 0.5rem;
  border: 1px solid currentcolor;
  border-radius: 0.375rem;
  padding: 0 0.375rem;
  color: var(--warn);
}
.warn {
  color: var(--warn);
}
.start {
  align-self: flex-start;
}
.label {
  display: block;
  margin-bottom: 0.5rem;
  color: var(--strong);
  font-weight: 500;
}
.hint {
  margin-top: 0.5rem;
}
</style>
