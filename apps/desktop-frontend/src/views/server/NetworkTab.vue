<script setup lang="ts">
import { PlusIcon } from '@orbiont/assets';
import { computed, ref, watch } from 'vue';
import { useRouter } from 'vue-router';

import * as api from '../../api';
import CopyField from '../../components/CopyField.vue';
import EulaCheckbox from '../../components/EulaCheckbox.vue';
import Notice from '../../components/Notice.vue';
import PortWindow from '../../components/PortWindow.vue';
import { confirm } from '../../composables/feedback';
import { DOMAIN } from '../../composables/publicAddress';
import { run, useServer } from '../../composables/servers';
import { t } from '../../i18n';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

/** What the server shows to the Internet besides the game. */
const props = defineProps<{ serverId: number }>();
const router = useRouter();
const { record, state } = useServer(() => props.serverId);

const MAP_NAMES: Record<api.MapKind, string> = { blueMap: 'BlueMap', dynmap: 'Dynmap' };

const network = ref<api.Network>();
const error = ref('');
const maps = ref<{ kind: api.MapKind; fits: boolean }[]>();
const consent = ref(false);
/** The map waiting for the person to accept the download of the textures. */
const asking = ref<{ install: api.MapKind | null } | null>(null);
const working = ref('');
/** Set up while running: it takes effect on the next start. */
const pending = ref(false);
const editing = ref<api.NetworkPort | 'new' | 'voice' | null>(null);

async function load() {
  const id = props.serverId;
  error.value = '';
  try {
    const found = await api.networkState(id);
    if (id !== props.serverId) return;
    network.value = found;
    if (!found.map && !maps.value) {
      const fit = await api.networkMaps(id);
      if (id === props.serverId) maps.value = fit;
    }
  } catch (e) {
    if (id === props.serverId) error.value = api.errorMessage(e);
  }
}
watch(
  () => props.serverId,
  () => {
    network.value = undefined;
    maps.value = undefined;
    asking.value = null;
    pending.value = false;
    void load();
  },
  { immediate: true },
);
watch(
  () => state.value?.running,
  () => (pending.value = false),
);

const running = computed(() => Boolean(state.value?.running));
const mapAddress = computed(() => `https://${network.value?.name}.${DOMAIN}/map`);
const full = computed(() => (network.value?.ports.length ?? 0) >= (network.value?.limit ?? 0));
const offerVoice = computed(() => Boolean(network.value?.voice) && !network.value?.ports.some((port) => port.voice));

async function act(name: string, action: () => Promise<unknown>, done?: string) {
  working.value = name;
  const worked = await run(action, done);
  await load();
  working.value = '';
  return worked;
}

/** BlueMap needs Minecraft's textures, and only the person can accept that. */
function share(install: api.MapKind | null) {
  const needs = install ? install === 'blueMap' && state.value?.eula !== true : network.value?.map?.needsConsent;
  consent.value = false;
  if (needs) asking.value = { install };
  else void finishSharing(install);
}

async function finishSharing(install: api.MapKind | null) {
  const wasRunning = running.value;
  const worked = await act(install ?? 'share', () => api.networkShareMap(props.serverId, install, consent.value), t('network.mapShared'));
  if (!worked) return;
  asking.value = null;
  pending.value = wasRunning;
}

const hide = () => act('share', () => api.networkHideMap(props.serverId));

async function remove(port: api.NetworkPort) {
  const { confirmed } = await confirm({
    title: t('network.removeTitle', { port: port.public }),
    text: t('network.removeText'),
    confirmLabel: t('network.remove'),
    danger: true,
  });
  if (confirmed) await act(`port-${port.public}`, () => api.networkRemovePort(props.serverId, port.public));
}

async function onSaved(voice: boolean) {
  editing.value = null;
  if (voice && running.value) pending.value = true;
  await load();
}

const protocols = (port: api.NetworkPort) => [port.tcp && 'TCP', port.udp && 'UDP'].filter(Boolean).join(' + ');
const nameOf = (port: api.NetworkPort) => (port.voice ? 'Simple Voice Chat' : port.label || t('network.unnamed'));
</script>

<template>
  <Notice v-if="error" kind="error" class="mb-4">
    {{ error }}
    <template #actions>
      <Button @click="load">{{ t('common.retry') }}</Button>
    </template>
  </Notice>
  <p v-if="!network && !error" class="m-0 text-secondary">{{ t('common.loading') }}</p>

  <template v-if="network">
    <Notice v-if="pending" kind="warning" class="mb-4">{{ t('props.savedRestart') }}</Notice>
    <Notice v-if="!network.name" class="mb-4">
      {{ t('network.noName') }}
      <template #actions>
        <Button @click="router.push({ query: { tab: 'friends' } })">{{ t('network.getName') }}</Button>
      </template>
    </Notice>

    <section class="panel">
      <h2 class="panel-title">{{ t('network.mapTitle') }}</h2>
      <p class="m-0 mt-1 max-w-2xl leading-relaxed text-secondary">{{ t('network.mapText') }}</p>

      <div v-if="asking" class="mt-4">
        <p class="m-0 mb-3 leading-relaxed text-secondary">{{ t('network.consent') }}</p>
        <EulaCheckbox v-model="consent" />
        <div class="mt-4 flex flex-wrap gap-2">
          <Button type="colored" :loading="Boolean(working)" :disabled="!consent || Boolean(working)" @click="finishSharing(asking.install)">
            {{ t(asking.install ? 'network.installMap' : 'network.shareMap') }}
          </Button>
          <Button :disabled="Boolean(working)" @click="asking = null">{{ t('common.cancel') }}</Button>
        </div>
      </div>

      <template v-else-if="network.map">
        <template v-if="network.shared && network.name">
          <CopyField :value="mapAddress" primary class="mt-4" />
          <p class="m-0 mt-2 text-sm text-secondary">{{ t(running ? 'network.mapOn' : 'network.mapOff') }}</p>
        </template>
        <p v-else class="m-0 mt-4 text-secondary">{{ t('network.mapPrivate', { map: MAP_NAMES[network.map.kind] }) }}</p>
        <div class="mt-4 flex flex-wrap gap-2">
          <Button v-if="running" @click="run(() => api.networkOpenMap(serverId, network!.shared))">{{ t('network.openMap') }}</Button>
          <Button v-if="network.shared && !network.map.needsConsent" :disabled="Boolean(working)" @click="hide">{{ t('network.hideMap') }}</Button>
          <Button v-else type="colored" :loading="working === 'share'" :disabled="Boolean(working) || !network.name" @click="share(null)">
            {{ t('network.shareMap') }}
          </Button>
        </div>
      </template>

      <p v-else-if="!maps" class="m-0 mt-4 text-secondary">{{ t('common.loading') }}</p>
      <p v-else-if="!maps.length" class="m-0 mt-4 text-secondary">{{ t('network.noMaps', { version: `${record?.kind} ${record?.version}` }) }}</p>
      <template v-else>
        <ul class="m-0 mt-3 list-none p-0">
          <li v-for="{ kind, fits } in maps" :key="kind" class="flex flex-wrap items-center gap-4 border-0 border-t border-solid border-surface-5 py-3">
            <div class="min-w-52 flex-1">
              <p class="m-0 font-semibold text-contrast">{{ MAP_NAMES[kind] }}</p>
              <p class="m-0 mt-0.5 text-sm text-secondary">{{ t(`network.about.${kind}`) }}</p>
              <p v-if="!fits" class="m-0 mt-0.5 text-sm text-secondary">{{ t('network.noVersion', { version: `${record?.kind} ${record?.version}` }) }}</p>
            </div>
            <Button :loading="working === kind" :disabled="!fits || running || Boolean(working)" @click="share(kind)">{{ t('network.installMap') }}</Button>
          </li>
        </ul>
        <p v-if="running" class="m-0 text-sm text-secondary">{{ t('network.stopToInstall') }}</p>
      </template>
    </section>

    <section class="panel mt-4">
      <div class="flex flex-wrap items-start gap-4">
        <div class="min-w-64 flex-1">
          <h2 class="panel-title">{{ t('network.portsTitle') }}</h2>
          <p class="m-0 mt-1 max-w-2xl leading-relaxed text-secondary">{{ t('network.portsText', { limit: network.limit }) }}</p>
        </div>
        <Button :disabled="!network.name || full || Boolean(working)" @click="editing = 'new'">
          <PlusIcon aria-hidden="true" /> {{ t('network.add') }}
        </Button>
      </div>

      <Notice v-if="offerVoice && network.name && !full" class="mt-4">
        {{ t('network.voiceFound') }}
        <template #actions>
          <Button @click="editing = 'voice'">{{ t('network.voiceOpen') }}</Button>
        </template>
      </Notice>

      <ul v-if="network.ports.length" class="m-0 mt-3 list-none p-0">
        <li v-for="port in network.ports" :key="port.public" class="border-0 border-t border-solid border-surface-5 py-4">
          <div class="flex flex-wrap items-center gap-3">
            <div class="min-w-52 flex-1">
              <p class="m-0 break-words font-semibold text-contrast">{{ port.local ? nameOf(port) : t('network.unset') }}</p>
              <p class="m-0 mt-0.5 text-sm text-secondary">
                {{ port.local ? t('network.leadsTo', { protocol: protocols(port), port: port.local }) : t('network.unsetText') }}
              </p>
            </div>
            <Button v-if="!port.voice" :disabled="Boolean(working)" @click="editing = port">{{ t('network.edit') }}</Button>
            <Button type="outlined" color="red" :loading="working === `port-${port.public}`" :disabled="Boolean(working)" @click="remove(port)">
              {{ t('network.remove') }}
            </Button>
          </div>
          <CopyField :value="`${network.name}.${DOMAIN}:${port.public}`" class="mt-3" />
          <p v-if="port.voice" class="field-hint">{{ t('network.voiceAutomatic') }}</p>
        </li>
      </ul>
      <p v-else class="m-0 mt-4 text-secondary">{{ t('network.noPorts') }}</p>
    </section>

    <PortWindow v-if="editing" :server-id="serverId" :port="editing" @saved="onSaved" @close="editing = null" />
  </template>
</template>
