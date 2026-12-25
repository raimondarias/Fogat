<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue';
import { useRouter } from 'vue-router';

import * as api from '../../api';
import SaveBar from '../../components/SaveBar.vue';
import Select from '../../components/Select.vue';
import StopFirst from '../../components/StopFirst.vue';
import { confirm, guardUnsaved } from '../../composables/feedback';
import {
  changeVersion,
  refreshServers,
  run,
  useServer,
} from '../../composables/servers';
import { isBedrock } from '../../composables/serverTabs';
import { t } from '../../i18n';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

const props = defineProps<{ serverId: number }>();
const router = useRouter();
const { record, state } = useServer(() => props.serverId);
const locked = computed(() => Boolean(state.value?.running || state.value?.busy));

// Name
const name = ref('');
const saving = ref(false);
function reset() {
  name.value = record.value?.name ?? '';
}
watch(() => record.value?.id, reset, { immediate: true });
const dirty = computed(
  () => record.value !== undefined && name.value.trim() !== record.value.name,
);
const valid = computed(() => Boolean(name.value.trim()));
guardUnsaved(() => dirty.value);

async function saveGeneral() {
  const current = record.value;
  if (!current || !dirty.value || !valid.value) return;
  saving.value = true;
  await run(() => api.renameServer(props.serverId, name.value), t('settings.saved'));
  await refreshServers();
  saving.value = false;
}

// Version
const versions = ref<string[]>([]);
const version = ref('');
const versionOptions = computed(() => versions.value.map((v) => ({ value: v, label: v })));

async function loadVersions() {
  if (!record.value) return;
  try {
    versions.value = await api.listVersions(record.value.kind);
    version.value = record.value.version;
    // Bedrock only offers its newest, so any other is older.
    if (!versions.value.includes(version.value)) {
      versions.value = isBedrock(record.value.kind)
        ? [...versions.value, version.value]
        : [version.value, ...versions.value];
    }
  } catch {
    versions.value = [record.value.version];
    version.value = record.value.version;
  }
}

async function applyVersion() {
  const current = record.value;
  if (!current) return;
  // Newest first: a higher index is an older version.
  const older = versions.value.indexOf(version.value) > versions.value.indexOf(current.version);
  const { confirmed, option } = await confirm({
    title: t('version.title', { version: version.value }),
    text: older ? t('version.older') : t('version.newer'),
    confirmLabel: t('version.button'),
    option: t('version.backup'),
    optionOn: true,
    danger: older,
  });
  if (confirmed) await changeVersion(props.serverId, version.value, option);
}

// Delete
async function remove() {
  const current = record.value;
  if (!current) return;
  const { confirmed, option } = await confirm({
    title: t('delete.title', { name: current.name }),
    text: t('delete.text'),
    option: t('delete.files'),
    confirmLabel: t('delete.button'),
    danger: true,
  });
  if (!confirmed) return;
  reset();
  const hadTunnel = state.value?.tunnelEnabled;
  const done = await run(async () => {
    if (hadTunnel) await api.tunnelDisable(props.serverId);
    await api.deleteServer(props.serverId, option);
  }, t('delete.done', { name: current.name }));
  if (done) await router.push('/');
  await refreshServers();
}

onMounted(() => {
  void loadVersions();
});
</script>

<template>
  <StopFirst v-if="state?.running" :server-id="serverId" :text="t('settings.stopFirst')" class="mb-5" />

  <form class="panel" novalidate @submit.prevent="saveGeneral">
    <label for="set-name" class="panel-title block">{{ t('create.name') }}</label>
    <Input id="set-name" v-model="name" wrapper-class="mt-3 w-full max-w-md" :maxlength="60" :error="!valid" />
  </form>

  <section class="panel mt-4">
    <h2 class="panel-title">{{ t('version.section') }}</h2>
    <p class="m-0 mt-1 leading-relaxed text-secondary">{{ t(isBedrock(record?.kind) ? 'create.versionBedrock' : 'version.text') }}</p>
    <div class="mt-4 flex flex-wrap items-center gap-3">
      <Select
        v-model="version"
        class="w-52"
        :options="versionOptions"
        :aria-label="t('version.section')"
        :disabled="locked || versions.length < 2"
      />
      <Button :disabled="locked || version === record?.version" @click="applyVersion">
        {{ t('version.button') }}
      </Button>
    </div>
  </section>

  <section class="panel mt-4 flex flex-wrap items-center gap-4">
    <div class="min-w-64 flex-1">
      <h2 class="panel-title">{{ t('delete.section') }}</h2>
      <p class="m-0 mt-1 text-secondary">{{ t('delete.hint') }}</p>
    </div>
    <Button type="outlined" color="red" :disabled="locked" @click="remove">{{ t('delete.button') }}</Button>
  </section>
  <SaveBar :shown="dirty" :saving="saving" :disabled="!valid" @save="saveGeneral" @reset="reset" />
</template>
