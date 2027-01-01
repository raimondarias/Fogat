<script setup lang="ts">
import { CopyIcon, PencilIcon } from '@orbiont/assets';
import { computed, nextTick, onMounted, ref, watch } from 'vue';

import * as api from '../../api';
import type { JavaInfo, Startup, StartupPreset } from '../../api';
import Notice from '../../components/Notice.vue';
import RamSelect from '../../components/RamSelect.vue';
import SaveBar from '../../components/SaveBar.vue';
import Select from '../../components/Select.vue';
import Switch from '../../components/Switch.vue';
import { guardUnsaved } from '../../composables/feedback';
import { loadMemory, memory } from '../../composables/memory';
import { streamerMode } from '../../composables/privacy';
import { copyText, refreshServers, run, useServer } from '../../composables/servers';
import { isBedrock, isNative } from '../../composables/serverTabs';
import { openSettings, settingsSection } from '../../composables/settingsWindow';
import { isFar } from '../../farCalls';
import { formatSize, t, tn } from '../../i18n';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

const props = defineProps<{ serverId: number }>();
const { record, state } = useServer(() => props.serverId);

/** Bedrock's server and Soulshale have no Java nor memory to choose. */
const native = computed(() => isNative(record.value?.kind));
/** Java, its command and the storage limit are only changed where the server is. */
const far = computed(() => isFar(props.serverId));
/** Sleeping needs a server that speaks Java Edition. */
const bedrock = computed(() => isBedrock(record.value?.kind));

type Form = Startup & { ramMb: number | undefined; there?: api.StartupInfo['there'] };
const form = ref<Form | null>(null);
const saved = ref('');
const recommended = ref<number | null>(null);
const failed = ref('');
// Storage limit, in GB; empty for none. Saved apart from the start options.
const limit = ref('');
const savedLimit = ref('');
const used = ref<number | null>(null);
const limitValid = computed(() => /^([1-9]\d{0,4}|100000)?$/.test(limit.value.trim()));
const startupDirty = computed(() => form.value !== null && JSON.stringify(form.value) !== saved.value);
const limitDirty = computed(() => limit.value.trim() !== savedLimit.value);
const dirty = computed(() => startupDirty.value || limitDirty.value);
guardUnsaved(() => dirty.value);

async function loadStorage() {
  if (far.value) return;
  try {
    const status = await api.storageStatus(props.serverId);
    used.value = status.bytes;
    savedLimit.value = limit.value = String(status.limitGb ?? '');
  } catch {
    // The limit stays as it was: nothing is saved unless it is changed.
  }
}

async function load() {
  failed.value = '';
  try {
    const { recommendedJava, ...rest } = await api.getStartup(props.serverId);
    recommended.value = recommendedJava;
    saved.value = JSON.stringify(rest);
    form.value = rest;
  } catch (error) {
    failed.value = api.errorMessage(error);
  }
}
function reset() {
  editing.value = false;
  draftError.value = '';
  limit.value = savedLimit.value;
  form.value = JSON.parse(saved.value) as Form;
}

// The command comes from the same code that starts the server.
const command = ref<string[]>([]);
const written = ref('');
const tuning = ref('');
const error = ref('');
let round = 0;
watch(
  form,
  async (value) => {
    if (native.value || far.value || !value?.ramMb || value.ramMb < 512) return;
    const { ramMb, ...startup } = value;
    const mine = ++round;
    try {
      const result = await api.previewStartup(props.serverId, ramMb, startup);
      if (mine !== round) return;
      [command.value, written.value, tuning.value, error.value] = [result.arguments, result.command, result.tuning, ''];
      // Another option of the page changed it: what is being written follows.
      if (editing.value && JSON.stringify(value) !== fromDraft) [draft.value, draftError.value] = [result.command, ''];
    } catch (reason) {
      if (mine === round) error.value = api.errorMessage(reason);
    }
  },
  { deep: true },
);

// Writing the command by hand. Each option of the page takes its part.
const editing = ref(false);
const draft = ref('');
const draftError = ref('');
const box = ref<HTMLTextAreaElement | null>(null);
let before = '';
let fromDraft = '';
let reading = 0;
let pause: ReturnType<typeof setTimeout> | undefined;
function fit() {
  if (!box.value) return;
  box.value.style.height = 'auto';
  box.value.style.height = `${box.value.scrollHeight + 2}px`;
}
watch(draft, () => void nextTick(fit));

async function edit() {
  before = JSON.stringify(form.value);
  // The next preview also fills it: the options may have just changed.
  fromDraft = '';
  [draft.value, draftError.value, editing.value] = [written.value, '', true];
  await nextTick();
  fit();
  box.value?.focus();
}
function onDraft() {
  clearTimeout(pause);
  reading++;
  pause = setTimeout(() => void readDraft(), 250);
}
/** Whether what is written is now in the form. */
async function readDraft(): Promise<boolean> {
  clearTimeout(pause);
  if (!form.value) return false;
  const mine = ++reading;
  const { ramMb: _, ...startup } = form.value;
  try {
    const made = await api.readStartupCommand(props.serverId, draft.value, startup);
    if (mine !== reading || !editing.value || !form.value) return false;
    draftError.value = '';
    const next: Form = { ...form.value, ...made.startup, ramMb: made.ramMb };
    fromDraft = JSON.stringify(next);
    form.value = next;
    return true;
  } catch (reason) {
    if (mine === reading) draftError.value = api.errorMessage(reason);
    return false;
  }
}
async function finishEditing() {
  if (await readDraft()) editing.value = false;
}
function cancelEditing() {
  clearTimeout(pause);
  reading++;
  [editing.value, draftError.value] = [false, ''];
  form.value = JSON.parse(before) as Form;
}
/** Chosen by hand, it starts from the options in use. */
function choosePreset(preset: StartupPreset) {
  if (!form.value) return;
  if (preset === 'custom' && !form.value.custom && !far.value) Object.assign(form.value, { custom: tuning.value, javaArgs: '' });
  form.value.preset = preset;
  if (preset === 'custom' && !editing.value && !far.value) void edit();
}

const pieces = computed(() =>
  ['java', ...command.value].map((text, index, all) => ({
    text: /[\s"']/.test(text) || !text ? `"${text.replaceAll('"', '\\"')}"` : text,
    kind: /^-Xm[sx]|ActiveProcessorCount/.test(text) ? 'memory' : index === 0 || all[index - 1] === '-jar' ? 'main' : 'plain',
  })),
);

const saving = ref(false);
const startupValid = computed(() => Boolean(form.value?.ramMb && form.value.ramMb >= 512 && !error.value && !draftError.value));
const valid = computed(() => limitValid.value && (!startupDirty.value || startupValid.value));
async function save() {
  // Saved with the keyboard right after writing.
  if (editing.value && !(await readDraft())) return;
  if (!form.value?.ramMb || !valid.value) return;
  saving.value = true;
  editing.value = false;
  if (limitDirty.value) {
    const text = limit.value.trim();
    if (await run(() => api.setStorageLimit(props.serverId, text ? Number(text) : null), t('settings.saved'))) {
      savedLimit.value = text;
    }
  }
  if (!startupDirty.value) {
    saving.value = false;
    return;
  }
  // Players read them in the language of whoever turned it on.
  if (form.value.sleepAfter) form.value.sleepTexts = sleepTexts();
  const { ramMb, ...startup } = form.value;
  if (await run(() => api.saveStartup(props.serverId, ramMb, startup), t('settings.saved'))) {
    saved.value = JSON.stringify(form.value);
    await refreshServers();
  }
  saving.value = false;
}

// Sleep
const sleepTexts = () => ({ list: t('sleep.list'), waking: t('sleep.waking'), denied: t('sleep.denied') });
const sleepOptions = computed(() => [
  { value: '0', label: t('sleep.never') },
  ...[...new Set([5, 10, 15, 30, 60, form.value?.sleepAfter || 10])]
    .sort((a, b) => a - b)
    .map((minutes) => ({ value: String(minutes), label: tn('sleep.after', minutes) })),
]);
const sleepAfter = computed({
  get: () => String(form.value?.sleepAfter ?? 0),
  set: (value) => {
    if (form.value) form.value.sleepAfter = Number(value);
  },
});

// Processor
const cpuOptions = computed(() => {
  const all = (far.value ? form.value?.there?.cores : memory.value?.cpuCores) ?? 1;
  const saved = form.value?.cpuCores ?? 0;
  const amounts = Array.from({ length: Math.max(all - 1, saved) }, (_, index) => index + 1);
  return [
    { value: '', label: far.value ? t('metrics.noLimit') : t('startup.cpuAll', { count: all }) },
    ...amounts.map((count) => ({ value: String(count), label: tn('startup.cpuCores', count) })),
  ];
});
const cpu = computed({
  get: () => String(form.value?.cpuCores ?? ''),
  set: (value) => {
    if (form.value) form.value.cpuCores = value ? Number(value) : null;
  },
});

// Java
const javas = ref<JavaInfo[]>([]);
async function loadJavas() {
  if (far.value) return;
  try {
    javas.value = await api.listJavas();
  } catch {
    // The automatic one can still be used.
  }
}
const javaOptions = computed(() => [
  { value: '', label: t('startup.javaAuto', { major: recommended.value ?? '?' }) },
  ...javas.value.map(({ major, resolvedPath }) => ({
    value: String(major),
    label: resolvedPath ? `Java ${major}` : t('startup.javaMissing', { major }),
  })),
]);
const chosenJava = computed({
  get: () => String(form.value?.javaMajor ?? ''),
  set: (value) => {
    if (form.value) form.value.javaMajor = value ? Number(value) : null;
  },
});
const missingJava = computed(() =>
  javas.value.some((java) => java.major === form.value?.javaMajor && !java.resolvedPath),
);
const oldJava = computed(
  () => recommended.value !== null && (form.value?.javaMajor ?? Infinity) < recommended.value,
);
// Java is installed in a window over this page.
watch(settingsSection, (section) => section || void loadJavas());

const everyPreset: StartupPreset[] = ['none', 'g1', 'players', 'mods', 'modpack', 'zgc', 'memory', 'shared', 'worldgen', 'custom'];
/** Writing its own needs the command. */
const presets = computed(() => everyPreset.filter((preset) => preset !== 'custom' || !far.value || form.value?.there?.hasCustom));
/** The one that suits its software and memory best. */
const suggested = computed<StartupPreset>(() => {
  const ram = form.value?.ramMb ?? 0;
  if (/^(neo)?forge$|^fabric$|^quilt$/i.test(record.value?.kind ?? '')) return ram >= 6144 ? 'modpack' : 'mods';
  return ram && ram < 2048 ? 'memory' : 'g1';
});

onMounted(() => {
  void load();
  void loadJavas();
  void loadMemory();
  void loadStorage();
});
</script>

<template>
  <Notice v-if="failed" kind="error">
    {{ failed }}
    <template #actions><Button @click="load">{{ t('common.retry') }}</Button></template>
  </Notice>
  <p v-else-if="!form" class="text-secondary">{{ t('common.loading') }}</p>
  <form v-else class="flex flex-col gap-4" novalidate @submit.prevent="save">
    <Notice v-if="state?.running">{{ t('startup.nextStart') }}</Notice>

    <template v-if="!native && !far">
    <section class="panel">
      <div class="flex items-start gap-4">
        <div class="min-w-0 flex-1">
          <h3 class="panel-title">{{ t('startup.command') }}</h3>
          <p class="m-0 mt-1 text-secondary">{{ t('startup.commandText') }}</p>
        </div>
        <template v-if="editing">
          <Button @click="cancelEditing">{{ t('common.cancel') }}</Button>
          <Button type="colored" :disabled="Boolean(draftError)" @click="finishEditing">{{ t('startup.commandDone') }}</Button>
        </template>
        <template v-else>
          <Button :disabled="Boolean(error)" @click="copyText(written)"><CopyIcon aria-hidden="true" /> {{ t('common.copy') }}</Button>
          <Button :disabled="Boolean(error)" @click="edit"><PencilIcon aria-hidden="true" /> {{ t('startup.commandEdit') }}</Button>
        </template>
      </div>
      <textarea
        v-if="editing"
        ref="box"
        v-model="draft"
        class="command is-editing mt-4 font-mono"
        :aria-label="t('startup.command')"
        :aria-invalid="Boolean(draftError)"
        aria-describedby="start-command-help"
        rows="4"
        autocomplete="off"
        autocapitalize="off"
        spellcheck="false"
        @input="onDraft"
        @keydown.enter.prevent="finishEditing"
        @keydown.esc.stop.prevent="cancelEditing"
      />
      <code v-else class="command mt-4" :class="error ? 'opacity-50' : ''">
        <span v-if="streamerMode">{{ t('privacy.hidden') }}</span>
        <template v-else v-for="(piece, index) in pieces" :key="index"><span :class="`is-${piece.kind}`">{{ piece.text }}</span>{{ ' ' }}</template>
      </code>
      <p v-if="draftError || error" id="start-command-help" class="field-error" role="alert">{{ draftError || error }}</p>
      <p v-else-if="editing" id="start-command-help" class="field-hint">{{ t('startup.commandHint') }}</p>
    </section>

    </template>

    <section v-if="!native || !far" class="panel">
      <h3 class="panel-title">{{ t(native ? 'metrics.storage' : 'startup.memory') }}</h3>
      <div class="mt-4 grid grid-cols-2 gap-x-6 gap-y-5">
        <template v-if="!native">
          <div>
            <label for="start-ram" class="field-label">{{ t('create.ram') }}</label>
            <RamSelect id="start-ram" v-model="form.ramMb" :total-mb="form.there?.totalMb" />
          </div>
          <div>
            <label for="start-cpu" class="field-label">{{ t('startup.cpu') }}</label>
            <Select id="start-cpu" v-model="cpu" :options="cpuOptions" />
            <p class="field-hint">{{ form.cpuCores ? t('startup.cpuHint') : t('startup.cpuAllHint') }}</p>
          </div>
        </template>
        <div v-if="!far">
          <label for="start-storage" class="field-label">{{ t('storage.limit') }}</label>
          <Input id="start-storage" v-model="limit" wrapper-class="w-full" inputmode="numeric" autocomplete="off" :placeholder="t('metrics.noLimit')" :error="!limitValid" aria-describedby="start-storage-help" />
          <p v-if="!limitValid" id="start-storage-help" class="field-error" role="alert">{{ t('storage.invalid') }}</p>
          <p v-else id="start-storage-help" class="field-hint">
            {{ used === null ? t('storage.hint') : t('storage.used', { size: formatSize(used) }) }}
          </p>
        </div>
        <div v-if="!native && !far">
          <label for="start-java" class="field-label">{{ t('startup.java') }}</label>
          <Select id="start-java" v-model="chosenJava" :options="javaOptions" />
          <p v-if="missingJava" class="field-error">
            {{ t('startup.javaInstall', { major: form.javaMajor ?? '' }) }}
            <button type="button" class="link-button" @click="openSettings('java')">{{ t('startup.javaManage') }}</button>
          </p>
          <p v-else-if="oldJava" class="m-0 mt-1.5 text-sm text-orange">{{ t('startup.javaOld', { major: recommended ?? '' }) }}</p>
          <p v-else class="field-hint">{{ t('startup.javaHint') }}</p>
        </div>
      </div>
      <Switch v-if="!native" v-model="form.reserveRam" class="mt-5" :label="t('startup.reserve')" :hint="far ? undefined : t('startup.reserveHint')" />
    </section>

    <template v-if="!native">
    <fieldset class="panel m-0 min-w-0">
      <legend class="panel-title float-start w-full p-0">{{ t('startup.preset') }}</legend>
      <p class="m-0 clear-both pt-1 text-secondary">{{ t('startup.presetText') }}</p>
      <div class="presets mt-4">
        <label v-for="preset in presets" :key="preset" class="choice" :class="preset === 'custom' ? 'col-span-full' : ''">
          <input :checked="form.preset === preset" type="radio" name="preset" :value="preset" class="sr-only" @change="choosePreset(preset)" />
          <span class="flex items-center gap-2 font-semibold text-contrast">
            <span class="choice-mark" aria-hidden="true" /> <span class="min-w-0">{{ t(preset === 'memory' ? 'startup.memoryPreset' : `startup.${preset}`) }}</span>
          </span>
          <span class="mt-1 block text-sm leading-snug text-secondary">{{ t(`startup.${preset}Text`) }}</span>
          <span v-if="preset === suggested" class="mt-2 inline-block rounded-full bg-button-bg px-2 py-0.5 text-xs font-medium text-primary">{{ t('startup.suggested') }}</span>
        </label>
      </div>
    </fieldset>
    </template>

    <section class="panel">
      <h3 class="panel-title">{{ t('startup.auto') }}</h3>
      <Switch v-model="form.autoStart" class="mt-4" :label="t('startup.autoStart')" :hint="t('startup.autoStartHint')" />
      <Switch v-model="form.restartOnCrash" class="mt-5" :label="t('startup.restart')" :hint="t('startup.restartHint')" />
      <div v-if="!bedrock" class="mt-5">
        <label for="start-sleep" class="field-label">{{ t('sleep.title') }}</label>
        <Select id="start-sleep" v-model="sleepAfter" :options="sleepOptions" />
        <p class="field-hint">{{ t('sleep.hint') }}</p>
      </div>
    </section>

    <section v-if="!native && !far" class="panel">
      <h3 class="panel-title">{{ t('startup.advanced') }}</h3>
      <p class="m-0 mt-1 text-secondary">{{ t('startup.advancedText') }}</p>
      <div class="mt-4 grid grid-cols-2 gap-x-6">
        <div>
          <label for="start-java-args" class="field-label">{{ t('startup.javaArgs') }}</label>
          <Input id="start-java-args" v-model="form.javaArgs" wrapper-class="w-full" input-class="font-mono !text-sm" placeholder="-Dfile.encoding=UTF-8" autocomplete="off" autocapitalize="off" :spellcheck="false" />
          <p class="field-hint">{{ t('startup.javaArgsHint') }}</p>
        </div>
        <div>
          <label for="start-server-args" class="field-label">{{ t('startup.serverArgs') }}</label>
          <Input id="start-server-args" v-model="form.serverArgs" wrapper-class="w-full" input-class="font-mono !text-sm" placeholder="--forceUpgrade" autocomplete="off" autocapitalize="off" :spellcheck="false" />
          <p class="field-hint">{{ t('startup.serverArgsHint') }}</p>
        </div>
      </div>
    </section>
  </form>
  <SaveBar :shown="dirty" :saving="saving" :disabled="!valid" @save="save" @reset="reset" />
</template>

<style scoped>
.command {
  display: block;
  border: 1px solid var(--surface-5);
  border-radius: 0.75rem;
  background: var(--console-bg);
  padding: 0.75rem 1rem;
  color: var(--color-text-tertiary);
  font-size: 0.8125rem;
  line-height: 1.6;
  overflow-wrap: anywhere;
  user-select: text;
}
.command.is-editing {
  width: 100%;
  resize: none;
  overflow: hidden;
  color: var(--color-text-primary);
}
.command.is-editing:focus {
  border-color: var(--color-brand);
  outline: none;
}
.command.is-editing[aria-invalid='true'] {
  border-color: var(--color-red);
}
.presets {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(12.5rem, 1fr));
  gap: 0.75rem;
}
.command span {
  /* An argument never breaks at its own hyphens. */
  display: inline-block;
  max-width: 100%;
}
.is-main {
  color: var(--color-text-primary);
}
.is-memory {
  color: var(--console-warn);
}
</style>
