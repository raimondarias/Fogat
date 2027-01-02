<script setup lang="ts">
import { ArrowLeft, LoaderCircle } from 'lucide-vue-next';
import { computed, nextTick, ref, watch } from 'vue';

import { canShareFiles, isMojangs } from '../../kinds';
import Eula from '../../components/Eula.vue';
import GameFiles from '../../components/GameFiles.vue';
import KindList from '../../components/KindList.vue';
import Sheet from '../../components/Sheet.vue';
import { problem, s, t } from '../../i18n';
import { ask, type Backup, type Creating, type Server } from '../../link';
import { useAnswer } from './load';
import Waiting from './Waiting.vue';

/** Turns a server of this phone into one of another software. */
export interface NewSoftware {
  kind: string;
  version: string;
  files: 'keep' | 'clean' | 'erase';
  eraseBackups: boolean;
  acceptEula: boolean;
}
const props = defineProps<{ server: Server }>();
const emit = defineEmits<{ close: []; change: [wanted: NewSoftware] }>();
const { data, failed, load } = useAnswer<Creating>(() => ({ do: 'creating' }));

const kind = ref('');
const version = ref('');
const versions = ref<string[] | null>(null);
const versionsFailed = ref('');
const files = ref<NewSoftware['files'] | null>(null);
const understood = ref(false);
const eraseBackups = ref(false);
const eula = ref(false);
/** The ones that would be deleted: locked ones stay. */
const deletable = ref(0);
void ask({ do: 'backups', server: props.server.id }).then(
  (all) => (deletable.value = (all as Backup[]).filter((one) => !one.locked).length),
  () => undefined,
);

const bedrock = computed(() => isMojangs(kind.value));
const cannotKeep = computed(() => !canShareFiles(props.server.kind, kind.value));
const older = computed(() => version.value.localeCompare(props.server.version, undefined, { numeric: true }) < 0);
/** A phone gets them from a PC first. */
const missing = computed(() => (kind.value === 'Horizon' && data.value?.gameFiles) || null);
const CHOICES = [
  ['keep', 'software.keep', 'software.keepText'],
  ['clean', 'software.clean', 'software.cleanText'],
  ['erase', 'software.erase', 'software.eraseText'],
] as const;
const complete = computed(
  () => !!version.value && !!files.value && (files.value !== 'erase' || understood.value) && (files.value === 'keep' || !bedrock.value || eula.value),
);
watch(files, () => ([understood.value, eraseBackups.value] = [false, false]));

let round = 0;
async function loadVersions() {
  const mine = ++round;
  [versions.value, versionsFailed.value, version.value] = [null, '', ''];
  try {
    const all = (await ask({ do: 'gameVersions', kind: kind.value })) as string[];
    if (mine !== round) return;
    versions.value = all;
    // The same one when it has it: the world is from there.
    version.value = all.includes(props.server.version) ? props.server.version : (all[0] ?? '');
  } catch (error) {
    if (mine === round) versionsFailed.value = problem(error);
  }
}
async function arrived() {
  await load();
  await loadVersions();
}
const top = ref<HTMLElement>();
const scroll = () => void nextTick(() => top.value?.closest('dialog')?.scrollTo(0, 0));
function choose(one: string) {
  [kind.value, files.value, eula.value] = [one, null, false];
  if (one) void loadVersions();
  scroll();
}
function submit() {
  if (!complete.value || !files.value) return;
  const keeps = files.value === 'keep';
  emit('change', { kind: kind.value, version: version.value, files: files.value, eraseBackups: eraseBackups.value, acceptEula: !keeps && eula.value });
}
</script>

<template>
  <Sheet :title="kind ? s('software.versionTitle', { kind }) : s('software.softwareTitle')" tall @close="emit('close')">
    <Waiting v-if="!data" :failed="failed" @retry="load" />
    <div v-else-if="!kind" ref="top" class="stack">
      <p class="soft">{{ s('software.softwareText') }}</p>
      <KindList :creating="data" :current="server.kind" @choose="choose" />
    </div>
    <form v-else ref="top" class="stack" @submit.prevent="submit">
      <button type="button" class="button start" @click="choose('')"><ArrowLeft class="flip" :size="20" aria-hidden="true" />{{ s('create.changeKind') }}</button>
      <p v-if="kind === 'Soulshale'" class="card warn">{{ s('soulshale.notice') }}</p>
      <p v-if="kind === 'Horizon'" class="card warn">{{ t('horizon.phone') }}</p>
      <GameFiles v-if="missing" :name="missing" @done="arrived" />
      <template v-else>
        <div v-if="versionsFailed" class="stack">
          <p class="warn" role="alert">{{ versionsFailed }}</p>
          <button type="button" class="button" @click="loadVersions">{{ t('common.retry') }}</button>
        </div>
        <p v-else-if="!versions" class="row soft" role="status"><LoaderCircle class="spin" :size="20" aria-hidden="true" />{{ s('create.versionsLoading') }}</p>
        <select v-else v-model="version" class="field" :aria-label="s('create.version')">
          <option v-for="one in versions" :key="one" :value="one">{{ one }}</option>
        </select>
        <fieldset>
          <legend>{{ s('software.filesTitle') }}</legend>
          <div class="list raised">
            <label v-for="[value, title, text] in CHOICES" :key="value" class="item row choice" :class="{ shut: value === 'keep' && cannotKeep }">
              <input v-model="files" type="radio" name="old-files" :value="value" :disabled="value === 'keep' && cannotKeep" />
              <span class="grow">
                <span class="strong" :class="{ danger: value === 'erase' }">{{ s(title) }}</span>
                <span class="soft small line">{{ s(value === 'keep' && cannotKeep ? 'software.cannotKeep' : text) }}</span>
              </span>
            </label>
          </div>
        </fieldset>
        <p v-if="files === 'keep' && older" class="warn small">{{ s('software.older') }}</p>
        <template v-if="files === 'erase'">
          <label v-if="deletable" class="row check"><input v-model="eraseBackups" type="checkbox" /><span class="grow">{{ s('software.eraseBackups', { count: deletable }) }}<span class="soft small line">{{ s('software.lockedStay') }}</span></span></label>
          <label class="row check"><input v-model="understood" type="checkbox" /><span class="grow strong">{{ s('software.understood') }}</span></label>
        </template>
        <template v-if="files && files !== 'keep'">
          <Eula v-model="eula" :bedrock="bedrock" />
          <p v-if="!eula" class="soft small">{{ s(bedrock ? 'eula.first' : 'software.eulaLater') }}</p>
        </template>
        <p v-if="server.running" class="warn small">{{ s('running.restarts') }}</p>
        <button type="submit" class="button wide" :class="files === 'erase' ? 'danger' : 'main'" :disabled="!complete">{{ s('software.change') }}</button>
      </template>
    </form>
  </Sheet>
</template>

<style scoped>
.start {
  align-self: flex-start;
}
.warn {
  color: var(--warn);
}
fieldset {
  min-width: 0;
  margin: 0;
  padding: 0;
  border: 0;
}
legend {
  margin-bottom: 0.625rem;
  padding: 0;
  color: var(--strong);
  font-weight: 600;
}
.choice + .choice {
  border-top: 1px solid var(--line);
}
.choice:has(:checked) {
  background: var(--raised);
}
.shut {
  opacity: 0.55;
}
.strong,
.line {
  display: block;
}
.strong {
  color: var(--strong);
}
.danger.strong {
  color: var(--bad);
}
input[type='radio'],
input[type='checkbox'] {
  flex-shrink: 0;
  width: 1.5rem;
  height: 1.5rem;
  margin: 0;
  accent-color: var(--brand);
}
.check {
  min-height: 2.75rem;
}
</style>
