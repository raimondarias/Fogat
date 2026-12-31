<script setup lang="ts">
import { BoxImportIcon, FolderOpenIcon, SpinnerIcon } from '@orbiont/assets';
import { open } from '@tauri-apps/plugin-dialog';
import { computed, onMounted, ref } from 'vue';
import { useRouter } from 'vue-router';

import * as api from '../api';
import Notice from '../components/Notice.vue';
import RamSelect from '../components/RamSelect.vue';
import { loadMemory } from '../composables/memory';
import { maskSensitive } from '../composables/privacy';
import Select from '../components/Select.vue';
import { refreshServers, run } from '../composables/servers';
import { isNative } from '../composables/serverTabs';
import { t } from '../i18n';
import { softwareIcon } from '../softwareIcons';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

const router = useRouter();
const path = ref('');
const info = ref<api.FolderInfo | null>(null);
const name = ref('');
const kind = ref('');
const version = ref('');
const ramMb = ref<number | undefined>(2048);
const importing = ref(false);

const kindOptions = computed(() => [
  { value: '', label: t('import.chooseKind') },
  ...api.SERVER_KINDS.map((k) => ({ value: k, label: k, icon: softwareIcon(k) })),
]);
const complete = computed(
  () => name.value.trim() && kind.value && /^\d+(\.\d+)+$/.test(version.value.trim()) && (ramMb.value ?? 0) >= 512,
);

async function pick() {
  const picked = await open({ directory: true, multiple: false, title: t('import.pick') });
  if (typeof picked !== 'string') return;
  await run(async () => {
    const found = await api.inspectServerFolder(picked);
    path.value = picked;
    info.value = found;
    name.value = found.name;
    kind.value = found.kind ?? '';
    version.value = found.version ?? '';
  });
}

async function submit() {
  if (!complete.value) return;
  importing.value = true;
  let id = 0;
  const imported = await run(async () => {
    const server = await api.importServer(
      {
        name: name.value.trim(),
        kind: kind.value,
        version: version.value.trim(),
        ramMb: ramMb.value as number,
      },
      path.value,
    );
    id = server.id;
    await refreshServers();
  }, t('import.done'));
  importing.value = false;
  if (imported) await router.push(`/server/${id}`);
}

onMounted(async () => {
  ramMb.value = (await loadMemory())?.suggestedMb ?? 2048;
});
</script>

<template>
  <h1 class="page-title">{{ t('import.title') }}</h1>
  <p class="m-0 mt-1 max-w-xl leading-relaxed text-secondary">{{ t('import.hint') }}</p>

  <div
    class="mt-6 flex items-center gap-4"
    :class="info ? 'max-w-lg' : 'flex-col rounded-2xl border border-dashed border-surface-5 bg-surface-2 px-6 py-12 text-center'"
  >
    <template v-if="!info">
      <BoxImportIcon class="size-[48px] text-secondary" aria-hidden="true" />
      <p class="m-0 max-w-md leading-relaxed text-secondary">{{ t('import.which') }}</p>
    </template>
    <Button :type="info ? 'base' : 'colored'" size="lg" :disabled="importing" @click="pick">
      <FolderOpenIcon aria-hidden="true" /> {{ info ? t('import.pickOther') : t('import.pick') }}
    </Button>
    <span v-if="path" class="min-w-0 flex-1 break-all text-sm text-secondary" dir="auto">{{ maskSensitive(path) }}</span>
  </div>

  <form v-if="info" class="mt-6 flex max-w-lg flex-col gap-6" novalidate @submit.prevent="submit">
    <Notice v-if="!info.looksLikeServer" kind="warning">{{ t('import.notServer') }}</Notice>
    <Notice v-else-if="!info.kind || !info.version" kind="warning">{{ t('import.incomplete') }}</Notice>
    <div>
      <label for="import-name" class="field-label">{{ t('create.name') }}</label>
      <Input id="import-name" v-model="name" wrapper-class="w-full" :maxlength="60" />
    </div>
    <div class="grid grid-cols-2 max-md:grid-cols-1 gap-4">
      <div>
        <label for="import-kind" class="field-label">{{ t('import.kind') }}</label>
        <Select id="import-kind" v-model="kind" :options="kindOptions" />
      </div>
      <div>
        <label for="import-version" class="field-label">{{ t('create.version') }}</label>
        <Input id="import-version" v-model="version" wrapper-class="w-full" placeholder="1.21.4" />
      </div>
    </div>
    <div v-if="!isNative(kind)">
      <label for="import-ram" class="field-label">{{ t('create.ram') }}</label>
      <RamSelect id="import-ram" v-model="ramMb" />
    </div>
    <div class="flex items-center gap-3">
      <Button type="colored" size="lg" native-type="submit" :loading="importing" :disabled="!complete">
        <SpinnerIcon v-if="importing" class="animate-spin" aria-hidden="true" />
        {{ importing ? t('import.importing') : t('import.submit') }}
      </Button>
    </div>
  </form>
</template>
