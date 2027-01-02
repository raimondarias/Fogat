<script setup lang="ts">
import { CheckIcon } from '@orbiont/assets';
import { computed, nextTick, onMounted, ref, watch } from 'vue';

import * as api from '../api';
import type { NewSoftware, OldFiles, ServerRecord } from '../api';
import { states } from '../composables/servers';
import { canShareFiles, isChorus, isHorizon, isMojangs, isSoulshale } from '../composables/serverTabs';
import { useVersions } from '../composables/versions';
import { t, type TextKey } from '../i18n';
import EulaCheckbox from './EulaCheckbox.vue';
import ModalWindow from './ModalWindow.vue';
import Notice from './Notice.vue';
import SoftwareCards from './SoftwareCards.vue';
import VersionField from './VersionField.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

/** Turns a server into one of another software, in three steps. */
const props = defineProps<{ server: ServerRecord }>();
const emit = defineEmits<{ close: []; change: [wanted: NewSoftware] }>();

const steps: TextKey[] = ['software.stepSoftware', 'software.stepVersion', 'software.stepFiles'];
const step = ref(0);
const direction = ref<'forward' | 'back'>('forward');
const body = ref<HTMLElement | null>(null);

const kind = ref('');
const { versions, version, loading, error, load } = useVersions(kind);
const files = ref<OldFiles | null>(null);
const understood = ref(false);
const eraseBackups = ref(false);
const acceptsEula = ref(false);
const bedrockProblem = ref<string | null>(null);
const backups = ref<api.BackupInfo[]>([]);
/** The ones that would be deleted: locked ones stay. */
const deletable = computed(() => backups.value.filter((backup) => !backup.locked).length);

const bedrock = computed(() => isMojangs(kind.value));
const cannotKeep = computed(() => !canShareFiles(props.server.kind, kind.value));
const older = computed(() => version.value.localeCompare(props.server.version, undefined, { numeric: true }) < 0);

const choices: { value: OldFiles; title: TextKey; text: TextKey }[] = [
  { value: 'keep', title: 'software.keep', text: 'software.keepText' },
  { value: 'clean', title: 'software.clean', text: 'software.cleanText' },
  { value: 'erase', title: 'software.erase', text: 'software.eraseText' },
];

const complete = computed(() => {
  if (step.value === 0) return Boolean(kind.value);
  if (step.value === 1) return Boolean(version.value) && !loading.value;
  if (!files.value) return false;
  if (files.value === 'erase' && !understood.value) return false;
  return files.value === 'keep' || !bedrock.value || acceptsEula.value;
});

watch(kind, () => {
  // Whatever was accepted was for another one.
  acceptsEula.value = false;
  if (cannotKeep.value && files.value === 'keep') files.value = null;
  void load();
});
watch(files, () => {
  understood.value = false;
  eraseBackups.value = false;
});

async function go(next: number) {
  direction.value = next > step.value ? 'forward' : 'back';
  step.value = next;
  await nextTick();
  // Still sliding in: focusing it must not scroll to where it is now.
  body.value?.querySelector<HTMLElement>(`[data-step="${next}"] h3`)?.focus({ preventScroll: true });
}

function submit() {
  if (!complete.value) return;
  if (step.value < 2) return void go(step.value + 1);
  const chosen = files.value as OldFiles;
  emit('change', {
    kind: kind.value,
    version: version.value,
    files: chosen,
    eraseBackups: chosen === 'erase' && eraseBackups.value,
    acceptEula: chosen !== 'keep' && acceptsEula.value,
  });
}

onMounted(async () => {
  void api.officialBedrockProblem().then((problem) => (bedrockProblem.value = problem));
  try {
    backups.value = await api.listBackups(props.server.id);
  } catch {
    // Without them there is just no option to delete them.
  }
});
</script>

<template>
  <ModalWindow :title="t('software.title')" large @close="emit('close')">
    <nav class="border-0 border-b border-solid border-surface-5 px-6 py-3" :aria-label="t('software.steps')">
      <ol class="m-0 flex list-none gap-6 p-0">
        <li v-for="(label, index) in steps" :key="label">
          <button
            type="button"
            class="step"
            :class="index === step ? 'text-contrast' : 'text-secondary'"
            :disabled="index >= step"
            :aria-current="index === step ? 'step' : undefined"
            @click="go(index)"
          >
            <span class="number" :class="index <= step ? 'is-reached' : ''">
              <CheckIcon v-if="index < step" class="size-3.5" aria-hidden="true" />
              <template v-else>{{ index + 1 }}</template>
            </span>
            {{ t(label) }}
          </button>
        </li>
      </ol>
    </nav>

    <div ref="body" class="relative min-h-0 flex-1 overflow-hidden">
      <Transition :name="direction">
        <div :key="step" :data-step="step" class="absolute inset-0 overflow-y-auto p-6">
          <template v-if="step === 0">
            <h3 tabindex="-1" class="panel-title">{{ t('software.softwareTitle') }}</h3>
            <p class="m-0 mt-1 text-secondary">{{ t('software.softwareText') }}</p>
            <SoftwareCards
              :bedrock-problem="bedrockProblem"
              :current="server.kind"
              :selected="kind || null"
              @choose="kind = $event"
            />
          </template>

          <div v-else-if="step === 1" class="max-w-lg">
            <h3 tabindex="-1" class="panel-title">{{ t('software.versionTitle', { kind }) }}</h3>
            <Notice v-if="isSoulshale(kind)" kind="warning" class="mt-4">{{ t('soulshale.notice') }}</Notice>
            <Notice v-if="isChorus(kind)" kind="warning" class="mt-4">{{ t('chorus.notice') }}</Notice>
            <Notice v-if="isHorizon(kind)" kind="warning" class="mt-4">{{ t('horizon.notice') }}</Notice>
            <label for="software-version" class="field-label mt-4">{{ t('create.version') }}</label>
            <VersionField
              id="software-version"
              v-model="version"
              :kind="kind"
              :versions="versions"
              :loading="loading"
              :error="error"
              @retry="load"
            />
          </div>

          <div v-else class="flex max-w-2xl flex-col gap-3">
            <h3 tabindex="-1" class="panel-title">{{ t('software.filesTitle') }}</h3>
            <div class="flex flex-col gap-2.5" role="radiogroup" :aria-label="t('software.filesTitle')">
              <label
                v-for="choice in choices"
                :key="choice.value"
                class="choice flex gap-3"
                :class="{ '!cursor-default opacity-50': choice.value === 'keep' && cannotKeep, 'is-danger': choice.value === 'erase' }"
              >
                <input
                  v-model="files"
                  type="radio"
                  name="old-files"
                  :value="choice.value"
                  class="sr-only"
                  :disabled="choice.value === 'keep' && cannotKeep"
                />
                <span class="choice-mark mt-1" aria-hidden="true" />
                <span class="min-w-0 flex-1">
                  <span class="block font-semibold" :class="choice.value !== 'erase' ? '' : files === 'erase' ? 'text-contrast' : 'text-red'">{{ t(choice.title) }}</span>
                  <span class="mt-0.5 block text-sm leading-snug text-secondary">{{ t(choice.text) }}</span>
                  <span v-if="choice.value === 'keep' && cannotKeep" class="mt-1 block text-sm text-orange">
                    {{ t('software.cannotKeep') }}
                  </span>
                </span>
              </label>
            </div>
            <Notice v-if="files === 'keep' && older" kind="warning">{{ t('software.older') }}</Notice>
            <div v-if="files === 'erase'" class="flex flex-col gap-3">
              <div v-if="deletable">
                <label class="flex cursor-pointer items-start gap-3">
                  <input v-model="eraseBackups" type="checkbox" class="check mt-[3px]" />
                  <span>{{ t('software.eraseBackups', { count: deletable }) }}</span>
                </label>
                <p class="m-0 ms-7 mt-1 text-sm text-secondary">{{ t('software.lockedStay') }}</p>
              </div>
              <label class="flex cursor-pointer items-start gap-3">
                <input v-model="understood" type="checkbox" class="check mt-[3px]" required />
                <span class="font-medium text-contrast">{{ t('software.understood') }}</span>
              </label>
            </div>
            <div v-if="files && files !== 'keep'" class="rounded-xl border border-solid border-surface-5 bg-surface-2 p-4">
              <EulaCheckbox v-model="acceptsEula" :bedrock="bedrock" />
              <p class="m-0 ms-7 mt-2 text-sm text-secondary">{{ t(bedrock ? 'eula.first' : 'software.eulaLater') }}</p>
            </div>
          </div>
        </div>
      </Transition>
    </div>

    <Notice v-if="step === 2 && states[server.id]?.running" kind="warning" class="mx-6 mb-4">{{ t('running.restarts') }}</Notice>
    <footer class="flex justify-end gap-2 border-0 border-t border-solid border-surface-5 px-6 py-4">
      <Button v-if="step" class="me-auto" @click="go(step - 1)">{{ t('software.back') }}</Button>
      <Button type="colored" :color="step === 2 && files === 'erase' ? 'red' : 'brand'" :disabled="!complete" @click="submit">
        {{ t(step === 2 ? 'software.change' : 'software.next') }}
      </Button>
    </footer>
  </ModalWindow>
</template>

<style scoped>
.step {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  border: 0;
  border-radius: 0.5rem;
  background: transparent;
  padding: 0;
  font: inherit;
  font-weight: 510;
  cursor: pointer;
}
.step:disabled {
  cursor: default;
}
.number {
  display: inline-flex;
  width: 1.5rem;
  height: 1.5rem;
  align-items: center;
  justify-content: center;
  border: 1px solid var(--surface-5);
  border-radius: 999px;
  font-size: 0.8rem;
}
.number.is-reached {
  border-color: var(--color-brand);
  background: var(--color-brand);
  color: var(--color-accent-contrast);
}
/* The global "reduce motion" rules turn these off. */
.forward-enter-active,
.forward-leave-active,
.back-enter-active,
.back-leave-active {
  transition: transform 0.22s ease;
}
.forward-enter-from,
.back-leave-to {
  transform: translateX(calc(var(--way) * 100%));
}
.forward-leave-to,
.back-enter-from {
  transform: translateX(calc(var(--way) * -100%));
}
</style>
