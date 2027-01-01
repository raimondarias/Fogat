<script setup lang="ts">
import { ArrowLeftIcon } from '@orbiont/assets';
import { computed, nextTick, onMounted, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';

import * as api from '../api';
import EulaCheckbox from '../components/EulaCheckbox.vue';
import ModpackBrowser from '../components/ModpackBrowser.vue';
import Notice from '../components/Notice.vue';
import PixelBanner from '../components/PixelBanner.vue';
import RamSelect from '../components/RamSelect.vue';
import Select from '../components/Select.vue';
import SoftwareCards from '../components/SoftwareCards.vue';
import VersionField from '../components/VersionField.vue';
import { loadMemory } from '../composables/memory';
import { forgetPack, packs } from '../composables/modpacks';
import { refreshServers, run, setUp } from '../composables/servers';
import { isBedrock, isHorizon, isNative, isSoulshale, startsHere } from '../composables/serverTabs';
import { useVersions } from '../composables/versions';
import { t } from '../i18n';
import { softwareIcon } from '../softwareIcons';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

type Step = 'kind' | 'modpack' | 'details';

const router = useRouter();
const route = useRoute();
const pack = ref<{ path: string; info: api.PackInfo; downloadId?: number } | null>(null);
const step = ref<Step>('kind');
const kind = ref('Paper');
const name = ref('');
const {
  versions,
  version,
  loading: loadingVersions,
  error: versionsError,
  load: loadVersions,
} = useVersions(kind);
const ramMb = ref<number | undefined>(undefined);
/** Arclight ships the same build numbers for Forge, NeoForge and Fabric. */
const arclightVariant = ref('neoforge');
const ARCLIGHT_VARIANTS = [
  { value: 'neoforge', label: 'NeoForge' },
  { value: 'forge', label: 'Forge' },
  { value: 'fabric', label: 'Fabric' },
];
const isArclight = computed(() => kind.value === 'Arclight' && !pack.value);
const acceptsEula = ref(false);
/** Why the official Bedrock server cannot run on this PC. */
const bedrockProblem = ref<string | null>(null);
const bedrock = computed(() => isBedrock(kind.value));
const native = computed(() => isNative(kind.value));
const submitted = ref(false);
const creating = ref(false);
const heading = ref<HTMLElement | null>(null);

const errors = computed(() => ({
  name: name.value.trim() ? '' : t('create.errorName'),
  version: version.value ? '' : t('create.errorVersion'),
  ram: Number.isInteger(ramMb.value) && (ramMb.value ?? 0) >= 512 ? '' : t('create.errorRam'),
  // Its licence comes before the download, not before the first start.
  eula: bedrock.value && !acceptsEula.value ? t('create.errorEula') : '',
}));

async function go(next: Step) {
  step.value = next;
  await nextTick();
  heading.value?.focus();
}

async function choosePack(path: string, info: api.PackInfo, downloadId?: number) {
  // The name of another modpack is not one that somebody chose.
  if (name.value === pack.value?.info.name) name.value = '';
  pack.value = { path, info, downloadId };
  kind.value = info.kind;
  version.value = info.version;
  versionsError.value = '';
  name.value ||= info.name;
  // A server with mods rarely works with less.
  if ((ramMb.value ?? 0) < 4096) ramMb.value = 4096;
  await go('details');
}

async function choose(option: string) {
  pack.value = null;
  kind.value = option;
  arclightVariant.value = 'neoforge';
  acceptsEula.value = false;
  submitted.value = false;
  void loadVersions();
  await go('details');
}

async function submit() {
  submitted.value = true;
  if (Object.values(errors.value).some(Boolean)) return;
  creating.value = true;
  let id = 0;
  const created = await run(async () => {
    const server = await api.createServer({
      name: name.value.trim(),
      kind: kind.value,
      version: version.value,
      ramMb: ramMb.value as number,
      variant: isArclight.value ? arclightVariant.value : null,
    });
    id = server.id;
    if (pack.value?.downloadId) forgetPack(pack.value.downloadId);
    // Not awaited: it goes on by itself and its page shows how it is doing.
    void setUp(id, { pack: pack.value?.path, eula: acceptsEula.value });
    await refreshServers();
  });
  creating.value = false;
  if (created) await router.push(`/server/${id}`);
}

/** Comes from the notice or the card of a modpack that was downloaded. */
watch(
  () => route.query.pack,
  (wanted) => {
    const found = packs.value.find((one) => one.id === Number(wanted));
    if (found?.file) void choosePack(found.file.path, found.file.info, found.id);
  },
  { immediate: true },
);

onMounted(async () => {
  void api.officialBedrockProblem().then((problem) => (bedrockProblem.value = problem));
  ramMb.value ??= (await loadMemory())?.suggestedMb ?? 2048;
});
</script>

<template>
  <template v-if="step === 'kind'">
    <h1 ref="heading" tabindex="-1" class="page-title">{{ t('create.kindTitle') }}</h1>
    <p class="m-0 mt-1 text-secondary">{{ t('create.kindHint') }}</p>
    <button type="button" class="banner-card modpack-card mt-6" @click="go('modpack')">
      <span class="banner h-28 w-full"><PixelBanner scene="modpack" animated class="absolute inset-0" /></span>
      <span class="block p-4">
        <span class="block text-lg font-bold text-contrast">{{ t('create.modpackTitle') }}</span>
        <span class="mt-0.5 block text-secondary">{{ t('create.modpackText') }}</span>
      </span>
    </button>
    <SoftwareCards :bedrock-problem="bedrockProblem" @choose="choose" />
  </template>

  <template v-else-if="step === 'modpack'">
    <button type="button" class="link-button inline-flex items-center gap-1.5 self-start" @click="go('kind')">
      <ArrowLeftIcon class="flip size-icon-sm" aria-hidden="true" /> {{ t('create.changeKind') }}
    </button>
    <h1 ref="heading" tabindex="-1" class="page-title mb-1 mt-3">{{ t('create.modpackTitle') }}</h1>
    <p class="m-0 mb-5 text-secondary">{{ t('create.modpackPick') }}</p>
    <ModpackBrowser :server-id="null" :action-label="t('create.modpackUse')" @picked="choosePack" />
  </template>

  <template v-else>
    <button type="button" class="link-button inline-flex items-center gap-1.5 self-start" @click="go(pack ? 'modpack' : 'kind')">
      <ArrowLeftIcon class="flip size-icon-sm" aria-hidden="true" /> {{ pack ? t('create.changePack') : t('create.changeKind') }}
    </button>
    <div class="banner mt-3 h-28 shrink-0 rounded-2xl">
      <PixelBanner :scene="pack ? 'modpack' : kind" animated class="absolute inset-0" />
    </div>
    <h1 ref="heading" tabindex="-1" class="page-title relative -mt-6 flex items-center gap-3 px-4">
      <img :src="softwareIcon(kind)" alt="" class="size-12 rounded-xl bg-surface-1 object-contain p-1" />
      <span class="pt-6">{{ pack ? pack.info.name : t('create.detailsTitle', { kind }) }}</span>
    </h1>
    <form class="mt-6 flex max-w-lg flex-col gap-6" novalidate @submit.prevent="submit">
      <Notice v-if="!startsHere(kind)" kind="error">{{ t('phone.notYet') }}</Notice>
      <Notice v-if="isSoulshale(kind)" kind="warning">{{ t('soulshale.notice') }}</Notice>
      <Notice v-if="isHorizon(kind)" kind="warning">{{ t('horizon.notice') }}</Notice>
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
      <div>
        <component :is="pack ? 'p' : 'label'" :for="pack ? undefined : 'field-version'" class="field-label !mt-0">
          {{ t('create.version') }}
        </component>
        <p v-if="pack && !versionsError" class="m-0">
          {{ t('create.packNeeds', { kind, version }) }}
        </p>
        <VersionField
          v-else
          id="field-version"
          v-model="version"
          :kind="kind"
          :versions="versions"
          :loading="loadingVersions"
          :error="versionsError"
          @retry="loadVersions"
        />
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
      <div>
        <Button type="colored" size="lg" native-type="submit" :loading="creating" :disabled="loadingVersions || Boolean(versionsError) || !startsHere(kind)">
          {{ acceptsEula ? t('create.submitStart') : t('create.submit') }}
        </Button>
      </div>
    </form>
  </template>
</template>

<style scoped>
.modpack-card {
  width: 100%;
  padding: 0;
  color: var(--color-text-default);
  font: inherit;
  text-align: start;
  cursor: pointer;
}
.modpack-card > * {
  display: block;
}
</style>
