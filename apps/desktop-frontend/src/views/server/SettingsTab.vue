<script setup lang="ts">
import { computed, ref, watch } from 'vue';

import * as api from '../../api';
import DuplicateWindow from '../../components/DuplicateWindow.vue';
import HostingWindow from '../../components/HostingWindow.vue';
import SaveBar from '../../components/SaveBar.vue';
import Select from '../../components/Select.vue';
import ServerDiscord from '../../components/ServerDiscord.vue';
import SoftwareWindow from '../../components/SoftwareWindow.vue';
import StopFirst from '../../components/StopFirst.vue';
import { confirm, guardUnsaved } from '../../composables/feedback';
import { renameServer, useServerActions } from '../../composables/serverActions';
import { changeSoftware, changeVersion, reinstall } from '../../composables/servers';
import { isBedrock, isSoulshale } from '../../composables/serverTabs';
import { t } from '../../i18n';
import { softwareIcon } from '../../softwareIcons';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

const props = defineProps<{ serverId: number }>();
const { record, state, moving, duplicateBlocked, hostingBlocked, duplicating, hosting, openHosting, remove } =
  useServerActions(() => props.serverId);
const locked = computed(() => Boolean(state.value?.running || state.value?.busy));

// Name
const name = ref('');
const saving = ref(false);
function reset() {
  name.value = record.value?.name ?? '';
}
// The name can also change from the server's menu.
watch(() => `${record.value?.id} ${record.value?.name}`, reset, { immediate: true });
const dirty = computed(
  () => record.value !== undefined && name.value.trim() !== record.value.name,
);
const valid = computed(() => Boolean(name.value.trim()));
guardUnsaved(() => dirty.value);

async function saveGeneral() {
  const current = record.value;
  if (!current || !dirty.value || !valid.value) return;
  saving.value = true;
  await renameServer(props.serverId, name.value);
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

async function applyReinstall() {
  const current = record.value;
  if (!current) return;
  const { confirmed } = await confirm({
    title: t('reinstall.title', { kind: current.kind, version: current.version }),
    text: t('reinstall.text'),
    confirmLabel: t('reinstall.button'),
  });
  if (confirmed) await reinstall(props.serverId);
}

// Software
const choosingSoftware = ref(false);
function applySoftware(wanted: api.NewSoftware) {
  choosingSoftware.value = false;
  void changeSoftware(props.serverId, wanted);
}

// Also after changing the software.
watch(() => `${record.value?.kind} ${record.value?.version}`, () => void loadVersions(), { immediate: true });
</script>

<template>
  <StopFirst v-if="state?.running" :server-id="serverId" :text="t('settings.stopFirst')" class="mb-5" />

  <form class="panel" novalidate @submit.prevent="saveGeneral">
    <label for="set-name" class="panel-title block">{{ t('create.name') }}</label>
    <Input id="set-name" v-model="name" wrapper-class="mt-3 w-full max-w-md" :maxlength="60" :error="!valid" />
  </form>

  <section class="panel mt-4">
    <h2 class="panel-title">{{ t('software.section') }}</h2>
    <div v-if="record" class="mt-3 flex flex-wrap items-center gap-3">
      <img :src="softwareIcon(record.kind)" alt="" class="size-10 object-contain" />
      <p class="m-0 min-w-40 flex-1 font-semibold text-contrast">{{ record.kind }} {{ record.version }}</p>
      <Button :disabled="locked" @click="applyReinstall">{{ t('reinstall.button') }}</Button>
      <Button :disabled="locked" @click="choosingSoftware = true">{{ t('software.title') }}</Button>
    </div>
    <h3 class="m-0 mt-5 text-base font-semibold text-contrast">{{ t('version.section') }}</h3>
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
      <h2 class="panel-title">{{ t('hosting.title') }}</h2>
      <p class="m-0 mt-1 text-secondary">{{ t(isBedrock(record?.kind) ? 'hosting.bedrock' : isSoulshale(record?.kind) ? 'hosting.soulshale' : 'hosting.text') }}</p>
    </div>
    <Button :disabled="Boolean(hostingBlocked)" @click="openHosting">
      {{ t(moving ? 'hosting.see' : 'hosting.open') }}
    </Button>
  </section>

  <ServerDiscord :server-id="serverId" />

  <section class="panel mt-4 flex flex-wrap items-center gap-4">
    <div class="min-w-64 flex-1">
      <h2 class="panel-title">{{ t('duplicate.section') }}</h2>
      <p id="duplicate-hint" class="m-0 mt-1 text-secondary">
        {{ t(state?.running ? 'duplicate.stopFirst' : 'duplicate.hint') }}
      </p>
    </div>
    <Button :disabled="Boolean(duplicateBlocked)" aria-describedby="duplicate-hint" @click="duplicating = true">
      {{ t('duplicate.button') }}
    </Button>
  </section>

  <section class="panel mt-4 flex flex-wrap items-center gap-4">
    <div class="min-w-64 flex-1">
      <h2 class="panel-title">{{ t('delete.section') }}</h2>
      <p class="m-0 mt-1 text-secondary">{{ t('delete.hint') }}</p>
    </div>
    <Button type="outlined" color="red" :disabled="locked" @click="remove">{{ t('delete.button') }}</Button>
  </section>
  <DuplicateWindow v-if="duplicating && record" :server="record" @close="duplicating = false" />
  <SoftwareWindow v-if="choosingSoftware && record" :server="record" @change="applySoftware" @close="choosingSoftware = false" />
  <HostingWindow v-if="hosting && record" :server="record" @close="hosting = false" />
  <SaveBar :shown="dirty" :saving="saving" :disabled="!valid" @save="saveGeneral" @reset="reset" />
</template>
