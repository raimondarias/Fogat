<script setup lang="ts">
import { CopyIcon } from '@orbiont/assets';
import { computed, onMounted, ref, watch } from 'vue';

import * as api from '../../api';
import type { JavaInfo, Startup, StartupPreset } from '../../api';
import Notice from '../../components/Notice.vue';
import RamSelect from '../../components/RamSelect.vue';
import SaveBar from '../../components/SaveBar.vue';
import Select from '../../components/Select.vue';
import Switch from '../../components/Switch.vue';
import { guardUnsaved } from '../../composables/feedback';
import { loadMemory, memory } from '../../composables/memory';
import { copyText, refreshServers, run, useServer } from '../../composables/servers';
import { isBedrock } from '../../composables/serverTabs';
import { openSettings, settingsSection } from '../../composables/settingsWindow';
import { t, tn } from '../../i18n';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

const props = defineProps<{ serverId: number }>();
const { record, state } = useServer(() => props.serverId);

/** Bedrock's server has no Java nor memory to choose. */
const bedrock = computed(() => isBedrock(record.value?.kind));

type Form = Startup & { ramMb: number | undefined };
const form = ref<Form | null>(null);
const saved = ref('');
const recommended = ref<number | null>(null);
const failed = ref('');
const dirty = computed(() => form.value !== null && JSON.stringify(form.value) !== saved.value);
guardUnsaved(() => dirty.value);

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
  form.value = JSON.parse(saved.value) as Form;
}

// The command comes from the same code that starts the server.
const command = ref<string[]>([]);
const error = ref('');
let round = 0;
watch(
  form,
  async (value) => {
    if (bedrock.value || !value?.ramMb || value.ramMb < 512) return;
    const { ramMb, ...startup } = value;
    const mine = ++round;
    try {
      const result = await api.previewStartup(props.serverId, ramMb, startup);
      if (mine === round) [command.value, error.value] = [result, ''];
    } catch (reason) {
      if (mine === round) error.value = api.errorMessage(reason);
    }
  },
  { deep: true },
);
const pieces = computed(() =>
  ['java', ...command.value].map((text, index, all) => ({
    text: /[\s"']/.test(text) || !text ? `"${text.replaceAll('"', '\\"')}"` : text,
    kind: /^-Xm[sx]|ActiveProcessorCount/.test(text) ? 'memory' : index === 0 || all[index - 1] === '-jar' ? 'main' : 'plain',
  })),
);

const saving = ref(false);
const valid = computed(() => Boolean(form.value?.ramMb && form.value.ramMb >= 512 && !error.value));
async function save() {
  if (!form.value?.ramMb || !valid.value) return;
  saving.value = true;
  const { ramMb, ...startup } = form.value;
  if (await run(() => api.saveStartup(props.serverId, ramMb, startup), t('settings.saved'))) {
    saved.value = JSON.stringify(form.value);
    await refreshServers();
  }
  saving.value = false;
}

// Processor
const cpuOptions = computed(() => {
  const all = memory.value?.cpuCores ?? 1;
  const saved = form.value?.cpuCores ?? 0;
  const amounts = Array.from({ length: Math.max(all - 1, saved) }, (_, index) => index + 1);
  return [
    { value: '', label: t('startup.cpuAll', { count: all }) },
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

const presets: StartupPreset[] = ['none', 'g1', 'zgc'];

onMounted(() => {
  void load();
  void loadJavas();
  void loadMemory();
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

    <template v-if="!bedrock">
    <section class="panel">
      <div class="flex items-start gap-4">
        <div class="min-w-0 flex-1">
          <h3 class="panel-title">{{ t('startup.command') }}</h3>
          <p class="m-0 mt-1 text-secondary">{{ t('startup.commandText') }}</p>
        </div>
        <Button :disabled="Boolean(error)" @click="copyText(pieces.map((piece) => piece.text).join(' '))">
          <CopyIcon aria-hidden="true" /> {{ t('common.copy') }}
        </Button>
      </div>
      <code class="command mt-4" :class="error ? 'opacity-50' : ''">
        <template v-for="(piece, index) in pieces" :key="index"><span :class="`is-${piece.kind}`">{{ piece.text }}</span>{{ ' ' }}</template>
      </code>
      <p v-if="error" class="field-error" role="alert">{{ error }}</p>
    </section>

    <section class="panel">
      <h3 class="panel-title">{{ t('startup.memory') }}</h3>
      <div class="mt-4 grid grid-cols-2 gap-x-6 gap-y-5">
        <div>
          <label for="start-ram" class="field-label">{{ t('create.ram') }}</label>
          <RamSelect id="start-ram" v-model="form.ramMb" />
        </div>
        <div>
          <label for="start-cpu" class="field-label">{{ t('startup.cpu') }}</label>
          <Select id="start-cpu" v-model="cpu" :options="cpuOptions" />
          <p class="field-hint">{{ form.cpuCores ? t('startup.cpuHint') : t('startup.cpuAllHint') }}</p>
        </div>
        <div class="col-span-2">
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
      <Switch v-model="form.reserveRam" class="mt-5" :label="t('startup.reserve')" :hint="t('startup.reserveHint')" />
    </section>

    <fieldset class="panel m-0 min-w-0">
      <legend class="panel-title float-left w-full p-0">{{ t('startup.preset') }}</legend>
      <p class="m-0 clear-both pt-1 text-secondary">{{ t('startup.presetText') }}</p>
      <div class="mt-4 grid grid-cols-3 gap-3">
        <label v-for="preset in presets" :key="preset" class="choice">
          <input v-model="form.preset" type="radio" name="preset" :value="preset" class="sr-only" />
          <span class="flex items-center gap-2 font-semibold text-contrast">
            <span class="choice-mark" aria-hidden="true" /> {{ t(`startup.${preset}`) }}
          </span>
          <span class="mt-1 block text-sm leading-snug text-secondary">{{ t(`startup.${preset}Text`) }}</span>
        </label>
      </div>
    </fieldset>
    </template>

    <section class="panel">
      <h3 class="panel-title">{{ t('startup.auto') }}</h3>
      <Switch v-model="form.autoStart" class="mt-4" :label="t('startup.autoStart')" :hint="t('startup.autoStartHint')" />
      <Switch v-model="form.restartOnCrash" class="mt-5" :label="t('startup.restart')" :hint="t('startup.restartHint')" />
    </section>

    <section v-if="!bedrock" class="panel">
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
