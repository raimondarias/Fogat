<script setup lang="ts">
import { ArrowLeftIcon } from '@orbiont/assets';
import { computed, nextTick, onMounted, ref } from 'vue';
import { useRouter } from 'vue-router';

import * as api from '../api';
import EulaCheckbox from '../components/EulaCheckbox.vue';
import ModpackBrowser from '../components/ModpackBrowser.vue';
import PixelBanner from '../components/PixelBanner.vue';
import Notice from '../components/Notice.vue';
import RamSelect from '../components/RamSelect.vue';
import { loadMemory } from '../composables/memory';
import Select from '../components/Select.vue';
import { refreshServers, run, setUp } from '../composables/servers';
import { isBedrock } from '../composables/serverTabs';
import { t, tBackend, type TextKey } from '../i18n';
import { softwareIcon } from '../softwareIcons';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

const groups: { title: TextKey; kinds: { name: string; text: TextKey }[] }[] = [
  {
    title: 'create.groupPlugins',
    kinds: [
      { name: 'Paper', text: 'kind.paper' },
      { name: 'Purpur', text: 'kind.purpur' },
    ],
  },
  {
    title: 'create.groupMods',
    kinds: [
      { name: 'Fabric', text: 'kind.fabric' },
      { name: 'NeoForge', text: 'kind.neoforge' },
      { name: 'Forge', text: 'kind.forge' },
      { name: 'Quilt', text: 'kind.quilt' },
    ],
  },
  { title: 'create.groupVanilla', kinds: [{ name: 'Vanilla', text: 'kind.vanilla' }] },
  { title: 'create.groupBedrock', kinds: [{ name: 'Bedrock', text: 'kind.bedrock' }] },
];

type Step = 'kind' | 'modpack' | 'details';

const router = useRouter();
const pack = ref<{ path: string; info: api.PackInfo } | null>(null);
const step = ref<Step>('kind');
const kind = ref('Paper');
const name = ref('');
const version = ref('');
const ramMb = ref<number | undefined>(undefined);
const acceptsEula = ref(false);
/** Why the official Bedrock server cannot run on this PC. */
const bedrockProblem = ref<string | null>(null);
const bedrock = computed(() => isBedrock(kind.value));
const submitted = ref(false);
const creating = ref(false);
const heading = ref<HTMLElement | null>(null);

const versions = ref<string[]>([]);
const versionOptions = computed(() => versions.value.map((v) => ({ value: v, label: v })));
const loadingVersions = ref(false);
const versionsError = ref('');

const errors = computed(() => ({
  name: name.value.trim() ? '' : t('create.errorName'),
  version: version.value ? '' : t('create.errorVersion'),
  ram: Number.isInteger(ramMb.value) && (ramMb.value ?? 0) >= 512 ? '' : t('create.errorRam'),
  // Its licence comes before the download, not before the first start.
  eula: bedrock.value && !acceptsEula.value ? t('create.errorEula') : '',
}));

async function loadVersions() {
  const wanted = kind.value;
  loadingVersions.value = true;
  versionsError.value = '';
  versions.value = [];
  version.value = '';
  try {
    const list = await api.listVersions(wanted);
    if (kind.value !== wanted) return;
    versions.value = list;
    version.value = list[0] ?? '';
  } catch (error) {
    if (kind.value === wanted) versionsError.value = api.errorMessage(error);
  } finally {
    if (kind.value === wanted) loadingVersions.value = false;
  }
}

async function go(next: Step) {
  step.value = next;
  await nextTick();
  heading.value?.focus();
}

async function choosePack(path: string, info: api.PackInfo) {
  pack.value = { path, info };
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
    });
    id = server.id;
    // Not awaited: it goes on by itself and its page shows how it is doing.
    void setUp(id, { pack: pack.value?.path, eula: acceptsEula.value });
    await refreshServers();
  });
  creating.value = false;
  if (created) await router.push(`/server/${id}`);
}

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
      <span class="banner h-28 w-full"><PixelBanner scene="modpack" class="absolute inset-0" /></span>
      <span class="block p-4">
        <span class="block text-lg font-bold text-contrast">{{ t('create.modpackTitle') }}</span>
        <span class="mt-0.5 block text-secondary">{{ t('create.modpackText') }}</span>
      </span>
    </button>
    <section v-for="group in groups" :key="group.title" class="mt-7">
      <h2 class="m-0 text-base font-bold text-contrast">{{ t(group.title) }}</h2>
      <div class="stagger mt-3 grid grid-cols-2 gap-4">
        <button
          v-for="option in group.kinds"
          :key="option.name"
          type="button"
          class="banner-card kind-card"
          :disabled="isBedrock(option.name) && bedrockProblem !== null"
          @click="choose(option.name)"
        >
          <span class="banner h-20 w-full"><PixelBanner :scene="option.name" class="absolute inset-0" /></span>
          <span class="kind-icon">
            <img :src="softwareIcon(option.name)" alt="" class="size-10 object-contain" />
          </span>
          <span class="block px-4 pb-4 pt-1.5">
            <span class="flex items-center gap-2 font-bold text-contrast">
              {{ option.name }}
              <span v-if="option.name === 'Paper'" class="rounded-md bg-surface-5 px-1.5 py-0.5 text-xs font-semibold">
                {{ t('create.recommended') }}
              </span>
            </span>
            <span class="mt-0.5 block text-sm leading-snug text-secondary">{{ t(option.text) }}</span>
            <span v-if="isBedrock(option.name) && bedrockProblem" class="mt-2 block text-sm leading-snug text-orange">
              {{ tBackend(bedrockProblem) }}
            </span>
          </span>
        </button>
      </div>
    </section>
  </template>

  <template v-else-if="step === 'modpack'">
    <button type="button" class="link-button inline-flex items-center gap-1.5 self-start" @click="go('kind')">
      <ArrowLeftIcon class="size-icon-sm" aria-hidden="true" /> {{ t('create.changeKind') }}
    </button>
    <h1 ref="heading" tabindex="-1" class="page-title mb-1 mt-3">{{ t('create.modpackTitle') }}</h1>
    <p class="m-0 mb-5 text-secondary">{{ t('create.modpackPick') }}</p>
    <ModpackBrowser :server-id="null" :action-label="t('create.modpackUse')" @picked="choosePack" />
  </template>

  <template v-else>
    <button type="button" class="link-button inline-flex items-center gap-1.5 self-start" @click="go(pack ? 'modpack' : 'kind')">
      <ArrowLeftIcon class="size-icon-sm" aria-hidden="true" /> {{ pack ? t('create.changePack') : t('create.changeKind') }}
    </button>
    <div class="banner mt-3 h-28 shrink-0 rounded-2xl">
      <PixelBanner :scene="pack ? 'modpack' : kind" class="absolute inset-0" />
    </div>
    <h1 ref="heading" tabindex="-1" class="page-title relative -mt-6 flex items-center gap-3 px-4">
      <img :src="softwareIcon(kind)" alt="" class="size-12 rounded-xl bg-surface-1 object-contain p-1" />
      <span class="pt-6">{{ pack ? pack.info.name : t('create.detailsTitle', { kind }) }}</span>
    </h1>
    <form class="mt-6 flex max-w-lg flex-col gap-6" novalidate @submit.prevent="submit">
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
      <div>
        <component :is="pack ? 'p' : 'label'" :for="pack ? undefined : 'field-version'" class="field-label !mt-0">
          {{ t('create.version') }}
        </component>
        <Notice v-if="versionsError" kind="error">
          {{ versionsError }}
          <template #actions>
            <Button @click="loadVersions">{{ t('common.retry') }}</Button>
          </template>
        </Notice>
        <p v-else-if="pack" class="m-0">
          {{ t('create.packNeeds', { kind, version }) }}
        </p>
        <template v-else>
          <Select
            id="field-version"
            v-model="version"
            :options="loadingVersions ? [{ value: '', label: t('create.versionsLoading') }] : versionOptions"
            :disabled="loadingVersions"
          />
          <p class="field-hint">{{ t(bedrock ? 'create.versionBedrock' : 'create.versionHint') }}</p>
        </template>
      </div>
      <div v-if="!bedrock">
        <label for="field-ram" class="field-label">{{ t('create.ram') }}</label>
        <RamSelect id="field-ram" v-model="ramMb" />
        <p v-if="submitted && errors.ram" class="field-error" role="alert">{{ errors.ram }}</p>
        <p v-else class="field-hint">{{ t('create.ramHint') }}</p>
      </div>
      <div class="rounded-xl border border-solid border-surface-5 bg-surface-2 p-4">
        <EulaCheckbox v-model="acceptsEula" :bedrock="bedrock" />
        <p v-if="submitted && errors.eula" class="field-error ml-7" role="alert">{{ errors.eula }}</p>
        <p v-else class="m-0 ml-7 mt-2 text-sm text-secondary">{{ t(bedrock ? 'eula.first' : 'create.eulaHint') }}</p>
      </div>
      <div>
        <Button type="colored" size="lg" native-type="submit" :loading="creating" :disabled="loadingVersions">
          {{ acceptsEula ? t('create.submitStart') : t('create.submit') }}
        </Button>
      </div>
    </form>
  </template>
</template>

<style scoped>
.kind-card,
.modpack-card {
  padding: 0;
  color: var(--color-text-default);
  font: inherit;
  text-align: left;
  cursor: pointer;
}
.modpack-card {
  width: 100%;
}
.kind-card:disabled {
  cursor: default;
}
.kind-card:disabled .banner,
.kind-card:disabled .kind-icon img {
  opacity: 0.45;
}
.kind-card > *,
.modpack-card > * {
  display: block;
}
.kind-card:focus-visible,
.modpack-card:focus-visible {
  outline: none;
  box-shadow: 0 0 0 4px var(--brand-shadow);
}
.kind-icon {
  position: relative;
  margin: -1.5rem 0 0 1rem;
  width: max-content;
  border-radius: 0.875rem;
  background: var(--surface-2);
  padding: 0.375rem;
}
</style>
