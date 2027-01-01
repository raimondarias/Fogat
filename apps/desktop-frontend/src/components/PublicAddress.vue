<script setup lang="ts">
import { ExternalIcon, GlobeIcon, LockIcon } from '@orbiont/assets';
import { computed, onMounted, onUnmounted, ref, watch } from 'vue';

import * as api from '../api';
import { confirm } from '../composables/feedback';
import { DOMAIN, NEAREST, useRegions } from '../composables/publicAddress';
import { run, useServer } from '../composables/servers';
import { isBedrock, isSoulshale } from '../composables/serverTabs';
import { openSettings, settingsSection } from '../composables/settingsWindow';
import { t, tBackend } from '../i18n';
import BedrockAddress from './BedrockAddress.vue';
import { privateValue } from '../composables/privacy';
import CopyField from './CopyField.vue';
import Notice from './Notice.vue';
import Select from './Select.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

/** The server's address under xero.lol, Fogat's own network. */
const props = defineProps<{ serverId: number }>();
/** The whole address, for the other cards of the page. */
const address = defineModel<string | null>('address', { default: null });
const { record, state } = useServer(() => props.serverId);

/** Where the network waits for Bedrock, whatever port the server has here. */
const BEDROCK_PORT = 19132;

const status = ref<api.PublicStatus | null>(null);
const overview = ref<api.PublicOverview | null>(null);
const pings = ref<[string, number][]>([]);
const error = ref('');
const name = ref('');
const region = ref(NEAREST);
const editing = ref(false);
const working = ref(false);
let gone = false;

const lost = computed(
  () =>
    Boolean(status.value?.name && overview.value) &&
    !overview.value?.names.some((n) => n.name === status.value?.name),
);
const free = computed(
  () =>
    overview.value?.names
      .map((n) => n.name)
      .filter((n) => n !== status.value?.name && !status.value?.used.includes(n)) ?? [],
);
const { nearest, regionOptions } = useRegions(overview, pings);
/** Who can join with the address. */
const editions = computed(() => {
  const kind = record.value?.kind;
  if (isBedrock(kind)) return t('public.bedrockOnly');
  if (!isSoulshale(kind)) return t(status.value?.bedrock ? 'public.both' : 'public.javaOnly');
  return status.value?.bedrock ? t('public.both') : '';
});
const live = computed(() => {
  if (state.value?.asleep) return t('public.asleep');
  if (!state.value?.running) return t('public.sleeping');
  if (status.value?.online) return t('public.online');
  const why = status.value?.error;
  return why ? `${t('public.connecting')} ${tBackend(why)}` : t('public.connecting');
});

watch(
  () => (status.value?.name && !lost.value ? `${status.value.name}.${DOMAIN}` : null),
  (now) => (address.value = now),
);

async function refresh() {
  const fresh = await api.publicStatus(props.serverId);
  if (!gone) status.value = fresh;
}

async function load() {
  error.value = '';
  try {
    await refresh();
    overview.value = await api.publicOverview();
    if (overview.value.regions.length > 1) pings.value = await api.publicMeasure(overview.value.regions);
  } catch (e) {
    error.value = api.errorMessage(e);
  }
}

const poll = setInterval(() => {
  if (!document.hidden && status.value?.name) refresh().catch(() => undefined);
}, 2000);

function edit() {
  name.value = '';
  editing.value = true;
}

async function claim(wanted: string) {
  if (!wanted.trim() || working.value) return;
  // One of this account may be in use on another device, and stops there.
  const named = wanted.trim().toLowerCase();
  const holder = overview.value?.names.find((n) => n.name === named)?.holder;
  if (holder && !holder.here) {
    const { confirmed } = await confirm({
      title: t('addresses.changeTitle'),
      text: t('addresses.willMove', { address: `${named}.${DOMAIN}`, server: holder.server, device: holder.device }),
      confirmLabel: t('addresses.change'),
    });
    if (!confirmed) return;
  }
  working.value = true;
  const place = region.value === NEAREST ? nearest.value : region.value;
  const done = await run(() => api.publicClaim(props.serverId, wanted, place), t('public.published'));
  if (done) {
    editing.value = false;
    await load();
  }
  working.value = false;
}

async function release() {
  const { confirmed } = await confirm({
    title: t('public.removeTitle'),
    text: t('public.removeText'),
    confirmLabel: t('friends.disable'),
    danger: true,
  });
  if (!confirmed) return;
  working.value = true;
  await run(() => api.publicRelease(props.serverId));
  await load();
  working.value = false;
}

onMounted(load);
watch(() => props.serverId, load);
// What the settings changed is seen on closing them.
watch(settingsSection, (section) => section === null && load());
onUnmounted(() => {
  gone = true;
  clearInterval(poll);
});
</script>

<template>
  <section class="panel">
    <h2 class="panel-title">{{ t('friends.internetTitle') }}</h2>
    <p class="m-0 mt-1 max-w-2xl leading-relaxed text-secondary">{{ t('public.text') }}</p>
    <p v-if="isSoulshale(record?.kind) && status?.bedrock" class="m-0 mt-2 max-w-2xl leading-relaxed text-secondary">
      {{ t('public.twoEditions') }}
    </p>

    <Notice v-if="error" kind="error" class="mt-4">
      {{ error }}
      <template #actions>
        <Button @click="load">{{ t('common.retry') }}</Button>
      </template>
    </Notice>
    <Notice v-if="lost" kind="warning" class="mt-4">{{ t('public.lost') }}</Notice>

    <template v-if="status?.name && !lost && !editing">
      <BedrockAddress
        v-if="isBedrock(record?.kind) || (isSoulshale(record?.kind) && status.bedrock)"
        :host="`${status.name}.${DOMAIN}`"
        :port="BEDROCK_PORT"
        primary
        class="mt-4"
      />
      <CopyField v-else :value="`${status.name}.${DOMAIN}`" primary class="mt-4" />
      <p class="m-0 mt-3 flex items-center gap-2 text-secondary" aria-live="polite">
        <span
          class="size-2.5 shrink-0 rounded-full"
          :class="status.online ? 'bg-green' : 'bg-surface-5'"
          aria-hidden="true"
        />
        {{ live }}
      </p>
      <p v-if="editions" class="m-0 mt-1 text-sm text-secondary">{{ editions }}</p>
      <div v-if="overview" class="mt-4 flex flex-wrap gap-2">
        <Button :disabled="working" @click="edit">{{ t('public.change') }}</Button>
        <Button :disabled="working" @click="release">{{ t('friends.disable') }}</Button>
      </div>
      <Notice v-if="overview && !overview.account" class="mt-4">
        {{ t('public.keep') }}
        <template #actions>
          <Button @click="openSettings('account')">{{ t('account.create') }}</Button>
        </template>
      </Notice>
    </template>

    <p v-else-if="!overview && !error" class="m-0 mt-4 text-secondary">{{ t('common.loading') }}</p>

    <form v-else-if="overview" class="mt-4 flex max-w-lg flex-col gap-4" novalidate @submit.prevent="claim(name)">
      <div>
        <label for="public-name" class="field-label">{{ t('public.name') }}</label>
        <div class="flex items-center gap-2">
          <Input
            id="public-name"
            v-model="name"
            wrapper-class="flex-1"
            :placeholder="t('public.example')"
            :maxlength="24"
            autocomplete="off"
            aria-describedby="public-domain"
          />
          <span id="public-domain" class="font-semibold text-contrast">.{{ DOMAIN }}</span>
        </div>
        <p class="field-hint">{{ t('public.count', { used: overview.names.length, limit: overview.limit }) }}<template v-if="!overview.account"> {{ t('addresses.more') }}</template></p>
      </div>
      <div v-if="free.length">
        <p class="field-label">{{ t('public.free') }}</p>
        <div class="flex flex-wrap gap-2">
          <Button v-for="n in free" :key="n" native-type="button" :disabled="working" @click="claim(n)">{{ privateValue(`${n}.${DOMAIN}`) }}</Button>
        </div>
      </div>
      <div v-if="overview.regions.length > 1">
        <label for="public-region" class="field-label">{{ t('public.region') }}</label>
        <Select id="public-region" v-model="region" :options="regionOptions" />
      </div>
      <div class="flex flex-wrap gap-2">
        <Button type="colored" native-type="submit" :loading="working" :disabled="!name.trim()">
          <GlobeIcon aria-hidden="true" /> {{ t('public.publish') }}
        </Button>
        <Button v-if="editing" @click="editing = false">{{ t('common.cancel') }}</Button>
      </div>
    </form>

    <p class="m-0 mt-5 flex max-w-2xl gap-2 text-sm leading-relaxed text-secondary">
      <LockIcon class="mt-0.5 size-4 shrink-0" aria-hidden="true" />
      {{ t('public.safe') }}
    </p>
    <div class="mt-3 flex flex-wrap gap-x-5 gap-y-2">
      <button type="button" class="link-button" @click="run(() => api.openLink('edge'))">{{ t('public.code') }} <ExternalIcon class="size-icon-sm shrink-0" aria-hidden="true" /></button>
      <button type="button" class="link-button" aria-haspopup="dialog" @click="openSettings('addresses')">
        {{ t('addresses.manage') }}
      </button>
    </div>
  </section>
</template>
