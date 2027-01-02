<script setup lang="ts">
import { FolderOpenIcon } from '@orbiont/assets';
import { computed, onMounted, ref, watch } from 'vue';
import { useRouter } from 'vue-router';

import * as api from '../api';
import { creatingServer } from '../composables/createWindow';
import { loadMemory } from '../composables/memory';
import { forgetPack, packs } from '../composables/modpacks';
import { pickOwnJar } from '../composables/ownJar';
import { refreshServers, run, setUp } from '../composables/servers';
import { isBedrock, isChorus, isHorizon, isMojangs, isNative, isSoulshale } from '../composables/serverTabs';
import { useVersions } from '../composables/versions';
import { KINDS_OF, OWN_JAR, OWN_JAR_KINDS, takesGeyser, type Edition } from '../editions';
import { formatRam, t } from '../i18n';
import { softwareIcon } from '../softwareIcons';
import EditionCards from './EditionCards.vue';
import EulaCheckbox from './EulaCheckbox.vue';
import ModalWindow from './ModalWindow.vue';
import ModpackBrowser from './ModpackBrowser.vue';
import Notice from './Notice.vue';
import PixelBanner from './PixelBanner.vue';
import RamSelect from './RamSelect.vue';
import Select from './Select.vue';
import SoftwareCards from './SoftwareCards.vue';
import StepSlider from './StepSlider.vue';
import VersionField from './VersionField.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

/** A new server, in three steps: its type, what it runs and the details. */
const router = useRouter();
const close = () => (creatingServer.value = null);

const step = ref(0);
const edition = ref<Edition>('java');
const pack = ref<{ path: string; info: api.PackInfo; downloadId?: number } | null>(null);
/** The person's own server.jar, and what was found out about it. */
const jar = ref<{ path: string; name: string; known: boolean } | null>(null);
const kind = ref('Paper');
const name = ref('');
// Its versions are the ones of the game: any fork is of one of them.
const versionsOf = computed(() => (edition.value === 'custom' ? 'Vanilla' : kind.value));
const {
  versions,
  version,
  loading: loadingVersions,
  error: versionsError,
  load: loadVersions,
} = useVersions(versionsOf);
const ramMb = ref<number | undefined>(undefined);
/** Arclight ships the same build numbers for Forge, NeoForge and Fabric. */
const arclightVariant = ref('neoforge');
const ARCLIGHT_VARIANTS = [
  { value: 'neoforge', label: 'NeoForge' },
  { value: 'forge', label: 'Forge' },
  { value: 'fabric', label: 'Fabric' },
];
const acceptsEula = ref(false);
/** Why the official Bedrock server cannot run on this PC. */
const bedrockProblem = ref<string | null>(null);
const submitted = ref(false);
const creating = ref(false);

const bedrock = computed(() => isMojangs(kind.value));
const native = computed(() => isNative(kind.value));
const isArclight = computed(() => kind.value === 'Arclight' && edition.value === 'java');
/** Soulshale takes them by itself. */
const needsGeyser = computed(() => edition.value === 'crossplay' && !isSoulshale(kind.value));
const shownVersions = computed(() => (needsGeyser.value ? versions.value.filter(takesGeyser) : versions.value));
const ownKinds = OWN_JAR_KINDS.map((one) => ({ value: one, label: one, icon: softwareIcon(one) }));

const errors = computed(() => ({
  name: name.value.trim() ? '' : t('create.errorName'),
  version: version.value ? '' : t('create.errorVersion'),
  ram: native.value || (Number.isInteger(ramMb.value) && (ramMb.value ?? 0) >= 512) ? '' : t('create.errorRam'),
  // Its licence comes before the download, not before the first start.
  eula: bedrock.value && !acceptsEula.value ? t('create.errorEula') : '',
}));

const scene = computed(() => {
  if (edition.value === 'modpack' || edition.value === 'custom') return edition.value;
  return kind.value;
});
const joins = computed(() => {
  if (isBedrock(kind.value)) return 'Bedrock';
  return edition.value === 'crossplay' || isSoulshale(kind.value) ? 'Java + Bedrock' : 'Java';
});
const facts = computed(() =>
  [
    [t('software.section'), pack.value || !version.value ? kind.value : `${kind.value} ${version.value}`],
    pack.value ? [t('create.version'), version.value] : null,
    jar.value ? [t('create.stepFile'), jar.value.name] : null,
    native.value || !ramMb.value ? null : [t('create.ram'), formatRam(ramMb.value)],
    [t('create.joins'), joins.value],
  ].filter((fact): fact is string[] => fact !== null),
);

function chooseEdition(chosen: Edition) {
  if (chosen !== edition.value) {
    pack.value = null;
    jar.value = null;
  }
  edition.value = chosen;
  step.value = 1;
}

function details() {
  acceptsEula.value = false;
  submitted.value = false;
  step.value = 2;
}

function chooseKind(chosen: string) {
  kind.value = chosen;
  arclightVariant.value = 'neoforge';
  void loadVersions();
  details();
}

function choosePack(path: string, info: api.PackInfo, downloadId?: number) {
  // The name of another modpack is not one that somebody chose.
  if (name.value === pack.value?.info.name) name.value = '';
  edition.value = 'modpack';
  jar.value = null;
  pack.value = { path, info, downloadId };
  kind.value = info.kind;
  version.value = info.version;
  versionsError.value = '';
  name.value ||= info.name;
  // A server with mods rarely works with less.
  if ((ramMb.value ?? 0) < 4096) ramMb.value = 4096;
  details();
}

const reading = ref(false);
async function chooseJar() {
  reading.value = true;
  await run(async () => {
    const found = await pickOwnJar();
    if (!found) return;
    jar.value = { path: found.path, name: found.name, known: Boolean(found.kind && found.version) };
    kind.value = found.kind ?? 'Vanilla';
    details();
    await loadVersions();
    if (!found.version) return;
    if (!versions.value.includes(found.version)) versions.value = [found.version, ...versions.value];
    version.value = found.version;
  });
  reading.value = false;
}

// The newest that Geyser may work with, when the one chosen is older.
watch(shownVersions, (list) => {
  if (needsGeyser.value && !list.includes(version.value)) version.value = list[0] ?? '';
});

async function submit() {
  submitted.value = true;
  if (creating.value || Object.values(errors.value).some(Boolean)) return;
  creating.value = true;
  let id = 0;
  const created = await run(async () => {
    const server = await api.createServer({
      name: name.value.trim(),
      kind: kind.value,
      version: version.value,
      ramMb: ramMb.value ?? 2048,
      variant: jar.value ? OWN_JAR : isArclight.value ? arclightVariant.value : null,
    });
    id = server.id;
    if (pack.value?.downloadId) forgetPack(pack.value.downloadId);
    // Not awaited: it goes on by itself and its page shows how it is doing.
    void setUp(id, {
      pack: pack.value?.path,
      jar: jar.value?.path,
      geyser: needsGeyser.value,
      eula: acceptsEula.value,
    });
    await refreshServers();
  });
  creating.value = false;
  if (!created) return;
  close();
  await router.push(`/server/${id}`);
}

/** Comes from the notice or the card of a modpack that was downloaded. */
watch(
  () => creatingServer.value?.pack,
  (wanted) => {
    const found = packs.value.find((one) => one.id === wanted);
    if (found?.file) choosePack(found.file.path, found.file.info, found.id);
  },
  { immediate: true },
);

onMounted(async () => {
  void api.officialBedrockProblem().then((problem) => (bedrockProblem.value = problem));
  ramMb.value ??= (await loadMemory())?.suggestedMb ?? 2048;
});
</script>

<template>
  <ModalWindow :title="t('servers.create')" large @close="close">
    <StepSlider :step="step">
      <div v-if="step === 0" class="p-6">
        <h3 data-heading tabindex="-1" class="panel-title">{{ t('create.kindTitle') }}</h3>
        <EditionCards @choose="chooseEdition" />
      </div>

      <div v-else-if="step === 1" class="flex min-h-full flex-col">
        <div class="flex-1 p-6">
        <template v-if="edition === 'modpack'">
          <h3 data-heading tabindex="-1" class="panel-title">{{ t('create.modpackTitle') }}</h3>
          <p class="m-0 mb-5 mt-1 text-secondary">{{ t('create.modpackPick') }}</p>
          <ModpackBrowser :server-id="null" :action-label="t('create.modpackUse')" @picked="choosePack" />
        </template>
        <template v-else-if="edition === 'custom'">
          <h3 data-heading tabindex="-1" class="panel-title">{{ t('create.customText') }}</h3>
          <p class="m-0 mt-1 max-w-2xl text-secondary">{{ t('create.customHint') }}</p>
          <div class="pick mt-5">
            <span class="banner h-36 w-full max-w-lg rounded-xl"><PixelBanner scene="custom" animated class="absolute inset-0" /></span>
            <Button type="colored" size="lg" :loading="reading" @click="chooseJar">
              <FolderOpenIcon aria-hidden="true" /> {{ t('create.customPick') }}
            </Button>
          </div>
          <Notice kind="warning" class="mt-5">{{ t('create.customTrust') }}</Notice>
        </template>
        <template v-else>
          <h3 data-heading tabindex="-1" class="panel-title">{{ t('software.softwareTitle') }}</h3>
          <p v-if="edition !== 'bedrock'" class="m-0 mt-1 text-secondary">{{ t(edition === 'crossplay' ? 'create.crossplayHint' : 'create.kindHint') }}</p>
          <SoftwareCards :bedrock-problem="bedrockProblem" :only="KINDS_OF[edition]" @choose="chooseKind" />
        </template>
        </div>
        <footer class="sticky bottom-0 z-10 flex border-0 border-t border-solid border-surface-5 bg-surface-1 px-6 py-4">
          <Button @click="step = 0">{{ t('software.back') }}</Button>
        </footer>
      </div>

      <form v-else class="flex min-h-full flex-col" novalidate @submit.prevent="submit">
        <div class="flex flex-1 items-start gap-8 p-6">
          <div class="flex min-w-0 flex-1 flex-col gap-5">
            <h3 data-heading tabindex="-1" class="panel-title break-words" dir="auto">
              {{ pack ? pack.info.name : t('create.detailsTitle', { kind: jar ? t('create.customTitle') : kind }) }}
            </h3>
            <Notice v-if="isSoulshale(kind)" kind="warning">{{ t('soulshale.notice') }}</Notice>
            <Notice v-if="isChorus(kind)" kind="warning">{{ t('chorus.notice') }}</Notice>
            <Notice v-if="isHorizon(kind)" kind="warning">{{ t('horizon.notice') }}</Notice>
            <Notice v-if="jar && !jar.known" kind="warning">{{ t('create.customUnknown') }}</Notice>
            <div>
              <label for="field-name" class="field-label">{{ t('create.name') }}</label>
              <Input
                id="field-name"
                v-model="name"
                wrapper-class="w-full"
                :placeholder="t('create.namePlaceholder')"
                :error="submitted && Boolean(errors.name)"
                :maxlength="60"
              />
              <p v-if="submitted && errors.name" class="field-error" role="alert">{{ errors.name }}</p>
            </div>
            <div v-if="isArclight">
              <label for="field-variant" class="field-label">{{ t('create.arclightType') }}</label>
              <Select id="field-variant" v-model="arclightVariant" :options="ARCLIGHT_VARIANTS" />
            </div>
            <div v-if="jar">
              <label for="field-base" class="field-label">{{ t('create.basedOn') }}</label>
              <Select id="field-base" v-model="kind" :options="ownKinds" />
              <p class="field-hint">{{ t('create.basedOnHint') }}</p>
            </div>
            <div v-if="!pack">
              <label for="field-version" class="field-label">{{ t('create.version') }}</label>
              <VersionField
                id="field-version"
                v-model="version"
                :kind="kind"
                :versions="shownVersions"
                :loading="loadingVersions"
                :error="versionsError"
                @retry="loadVersions"
              />
              <p v-if="submitted && errors.version && !loadingVersions && !versionsError" class="field-error" role="alert">{{ errors.version }}</p>
            </div>
            <div v-if="!native">
              <label for="field-ram" class="field-label">{{ t('create.ram') }}</label>
              <RamSelect id="field-ram" v-model="ramMb" />
              <p v-if="submitted && errors.ram" class="field-error" role="alert">{{ errors.ram }}</p>
              <p v-else class="field-hint">{{ t('create.ramHint') }}</p>
            </div>
            <div class="rounded-xl border border-solid border-surface-5 bg-surface-2 p-4">
              <EulaCheckbox v-model="acceptsEula" :bedrock="bedrock" />
              <p v-if="submitted && errors.eula" class="field-error ms-7" role="alert">{{ errors.eula }}</p>
              <p v-else class="m-0 ms-7 mt-2 text-sm text-secondary">{{ t(bedrock ? 'eula.first' : 'create.eulaHint') }}</p>
            </div>
          </div>
          <aside class="sticky top-6 w-72 shrink-0 overflow-hidden rounded-2xl border border-solid border-surface-5 bg-surface-2">
            <div class="banner h-28"><PixelBanner :scene="scene" animated class="absolute inset-0" /></div>
            <div class="p-4 pt-0">
              <span class="summary-icon"><img :src="softwareIcon(kind)" alt="" class="size-10 object-contain" /></span>
              <p class="m-0 mt-2 break-words text-lg font-bold text-contrast" dir="auto">{{ name.trim() || t('create.namePlaceholder') }}</p>
              <dl class="m-0 mt-3 flex flex-col gap-2.5 text-sm">
                <div v-for="[label, value] in facts" :key="label">
                  <dt class="text-secondary">{{ label }}</dt>
                  <dd class="m-0 break-words text-contrast">{{ value }}</dd>
                </div>
              </dl>
            </div>
          </aside>
        </div>
        <footer class="sticky bottom-0 z-10 flex justify-between gap-2 border-0 border-t border-solid border-surface-5 bg-surface-1 px-6 py-4">
          <Button :disabled="creating" @click="step = 1">{{ t('software.back') }}</Button>
          <Button type="colored" native-type="submit" :loading="creating" :disabled="loadingVersions">
            {{ acceptsEula ? t('create.submitStart') : t('create.submit') }}
          </Button>
        </footer>
      </form>
    </StepSlider>
  </ModalWindow>
</template>

<style scoped>
.pick {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 1.25rem;
  border: 1px solid var(--surface-5);
  border-radius: 1rem;
  background: var(--surface-2);
  padding: 1rem 1rem 1.25rem;
}
.summary-icon {
  position: relative;
  display: block;
  width: max-content;
  margin-top: -1.5rem;
  border-radius: 0.875rem;
  background: var(--surface-2);
  padding: 0.375rem;
}
</style>
