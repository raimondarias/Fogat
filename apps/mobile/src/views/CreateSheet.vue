<script setup lang="ts">
import { ArrowLeft, LoaderCircle } from 'lucide-vue-next';
import { computed, onUnmounted, ref, watch } from 'vue';

import { isBedrock, isMojangs, isNative } from '../kinds';
import { KINDS_OF, takesGeyser } from '../../../desktop-frontend/src/editions';

import Eula from '../components/Eula.vue';
import GameFiles from '../components/GameFiles.vue';
import KindList from '../components/KindList.vue';
import Scene from '../components/Scene.vue';
import Sheet from '../components/Sheet.vue';
import { run } from '../feedback';
import { inside, onBack } from '../here';
import { formatSize, loadSettingTexts, locale, problem, s, t } from '../i18n';
import { ask, link, type Creating } from '../link';
import { calm } from '../motion';
import { useAnswer } from './manage/load';
import Waiting from './manage/Waiting.vue';

/** A new server, in the three steps of the desktop: its type, what it runs and the details. */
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

type Edition = keyof typeof KINDS_OF;
const EDITIONS: { edition: Edition; title: string; text: string; scene: string }[] = [
  { edition: 'java', title: 'Java', text: 'create.javaText', scene: 'Vanilla' },
  { edition: 'bedrock', title: 'Bedrock', text: 'create.bedrockText', scene: 'Bedrock' },
  { edition: 'crossplay', title: 'Crossplay', text: 'create.crossplayText', scene: 'crossplay' },
];
const step = ref(0);
const edition = ref<Edition>('java');
const kind = ref('');
/** What the PC has and no list here knows goes with Java, so it is not lost. */
function kindsOf(one: Edition): string[] {
  if (one !== 'java') return KINDS_OF[one];
  const known = Object.values(KINDS_OF).flat();
  return [...KINDS_OF.java, ...(data.value?.kinds.filter((other) => !known.includes(other)) ?? [])];
}
const offered = computed(() =>
  EDITIONS.filter((one) => (one.edition !== 'crossplay' || data.value?.crossplay === true) && kindsOf(one.edition).some((k) => data.value?.kinds.includes(k))),
);
/** Soulshale takes Bedrock players by itself. */
const needsGeyser = computed(() => edition.value === 'crossplay' && kind.value !== 'Soulshale');
const bedrock = computed(() => isMojangs(kind.value));
/** One program, no Java: no memory to choose. */
const native = computed(() => isNative(kind.value));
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
const shownVersions = computed(() => (needsGeyser.value ? (versions.value?.filter(takesGeyser) ?? []) : (versions.value ?? [])));
/** Only the versions of the latest kind count. */
let round = 0;
async function loadVersions() {
  const mine = ++round;
  [versions.value, versionsFailed.value, version.value] = [null, '', ''];
  try {
    const all = (await ask({ do: 'gameVersions', kind: kind.value })) as string[];
    if (mine !== round) return;
    versions.value = all.filter((one) => /^[\w.:-]+$/.test(one));
    version.value = shownVersions.value[0] ?? '';
  } catch (error) {
    if (mine === round) versionsFailed.value = problem(error);
  }
}

const sheet = ref<InstanceType<typeof Sheet>>();
const way = ref<'forward' | 'backward'>('forward');
const creating = ref(false);
function go(to: number) {
  way.value = to > step.value ? 'forward' : 'backward';
  step.value = to;
  void sheet.value?.restart();
}
function chooseEdition(one: Edition) {
  edition.value = one;
  go(1);
}
function choose(one: string) {
  [kind.value, eula.value, ramMb.value] = [one, false, data.value?.suggestedMb ?? 2048];
  void loadVersions();
  go(2);
}
function back() {
  if (creating.value) return;
  eula.value = false;
  go(step.value - 1);
}
/** Past the first step, Android's "back" goes one step back and does not close. */
let leaveBack: (() => void) | undefined;
watch(
  () => step.value > 0,
  (inner) => {
    leaveBack?.();
    leaveBack = inner ? onBack(back) : undefined;
  },
);
onUnmounted(() => leaveBack?.());

const sizes = computed(() => {
  const most = data.value?.totalMb ?? 16 * 1024;
  const usual = [1, 2, 3, 4, 6, 8, 12, 16, 24, 32, 48, 64].map((gb) => gb * 1024);
  return [...new Set([...usual, data.value?.suggestedMb ?? 2048])].filter((mb) => mb <= most).sort((a, b) => a - b);
});

const blocked = computed(() => creating.value || link.phase !== 'online' || !name.value.trim() || !version.value || (bedrock.value && !eula.value));
async function create() {
  if (blocked.value) return;
  creating.value = true;
  await run(async () => {
    const id = (await ask({ do: 'createServer', name: name.value.trim(), kind: kind.value, version: version.value, ramMb: ramMb.value, eula: eula.value, ...(needsGeyser.value && { geyser: true as const }) })) as number;
    emit('created', id);
  });
  creating.value = false;
}
</script>

<template>
  <Sheet
    ref="sheet"
    :title="!ready ? t('home.create') : step === 0 ? s('create.kindTitle') : step === 1 ? s('software.softwareTitle') : s('create.detailsTitle', { kind })"
    tall
    @close="emit('close')"
  >
    <Waiting v-if="!ready || !data" :failed="textsFailed || failed" @retry="textsFailed ? prepare() : load()" />
    <div v-else class="steps">
      <Transition :name="way" :css="!calm()">
        <ul v-if="step === 0" key="0" class="step stack">
          <li v-for="one in offered" :key="one.edition">
            <button type="button" class="edition" @click="chooseEdition(one.edition)">
              <span class="scenery"><Scene :of="one.scene" lit /></span>
              <span class="about">
                <span class="name">{{ one.title }}</span>
                <span class="soft small">{{ s(one.text) }}</span>
              </span>
            </button>
          </li>
        </ul>
        <div v-else-if="step === 1" key="1" class="step stack">
          <p v-if="edition !== 'bedrock'" class="soft">{{ s(edition === 'crossplay' ? 'create.crossplayHint' : 'create.kindHint') }}</p>
          <KindList :creating="data" :only="kindsOf(edition)" @choose="choose" />
        </div>
        <form v-else id="new-server" key="2" class="step stack" @submit.prevent="create">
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
                <option v-for="one in shownVersions" :key="one" :value="one">{{ one }}</option>
              </select>
              <p class="soft small hint">{{ s(isBedrock(kind) ? 'create.versionBedrock' : 'create.versionHint') }}</p>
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
          </template>
        </form>
      </Transition>
    </div>
    <template v-if="step && data" #foot>
      <button type="button" class="button" :disabled="creating" @click="back"><ArrowLeft class="flip" :size="20" aria-hidden="true" />{{ s('software.back') }}</button>
      <button v-if="step === 2 && !missing" type="submit" form="new-server" class="button main submit" :disabled="blocked">
        <LoaderCircle v-if="creating" class="spin" :size="20" aria-hidden="true" />{{ t(eula ? 'create.andStart' : 'create.only') }}
      </button>
    </template>
  </Sheet>
</template>

<style scoped>
.warn {
  color: var(--warn);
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
.submit {
  margin-inline-start: auto;
}
.edition {
  display: block;
  width: 100%;
  border: 1px solid var(--line);
  border-radius: 1.25rem;
  background: var(--card);
  overflow: hidden;
  text-align: start;
}
.scenery {
  display: block;
  height: 6.5rem;
}
.about {
  display: block;
  padding: 0.625rem 0.875rem 0.75rem;
}
.name {
  display: block;
  color: var(--strong);
  font-size: 1.125rem;
  font-weight: 600;
}
/* From one side of the sheet to the other; the room around keeps the focus ring whole. */
.steps {
  position: relative;
  margin: -0.25rem -1.25rem 0;
  overflow: hidden;
}
.step {
  padding: 0.25rem 1.25rem;
}
.forward-enter-active,
.forward-leave-active,
.backward-enter-active,
.backward-leave-active {
  transition: transform 0.32s var(--ease), opacity 0.32s;
}
/* The one that leaves takes no room and cannot be used. */
.forward-leave-active,
.backward-leave-active {
  position: absolute;
  inset: 0 0 auto;
  pointer-events: none;
}
.forward-enter-from,
.backward-leave-to {
  transform: translateX(calc(var(--way) * 100%));
  opacity: 0;
}
.forward-leave-to,
.backward-enter-from {
  transform: translateX(calc(var(--way) * -100%));
  opacity: 0;
}
</style>
