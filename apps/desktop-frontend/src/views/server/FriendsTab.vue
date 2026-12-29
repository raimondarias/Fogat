<script setup lang="ts">
import { ExternalIcon, GlobeIcon, SpinnerIcon } from '@orbiont/assets';
import { computed, onMounted, onUnmounted, ref } from 'vue';

import * as api from '../../api';
import BedrockAddress from '../../components/BedrockAddress.vue';
import BedrockPlayers from '../../components/BedrockPlayers.vue';
import CopyField from '../../components/CopyField.vue';
import InviteFriends from '../../components/InviteFriends.vue';
import PublicAddress from '../../components/PublicAddress.vue';
import Notice from '../../components/Notice.vue';
import { confirm } from '../../composables/feedback';
import { refreshStates, run, useServer } from '../../composables/servers';
import { isBedrock, isSoulshale } from '../../composables/serverTabs';
import { t } from '../../i18n';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

const props = defineProps<{ serverId: number }>();
const { record, state } = useServer(() => props.serverId);

const bedrock = computed(() => isBedrock(record.value?.kind));
/** Takes Bedrock players by itself, with nothing to install. */
const soulshale = computed(() => isSoulshale(record.value?.kind));

const lanIp = ref<string | null>(null);
const publicAddress = ref<string | null>(null);
/** Where Bedrock players get into this Java server, on this PC. */
const bedrockPort = ref<number | null>(null);
const linked = ref<boolean | null>(null);
const connected = ref(false);
const tunnel = ref<api.TunnelInfo | null>(null);
const error = ref('');
const claim = ref<{ code: string; url: string } | null>(null);
const working = ref(false);
let timer: ReturnType<typeof setTimeout> | undefined;
let gone = false;

/** Minecraft uses 25565 when the address has no port. */
const withPort = (host: string) => (state.value?.port === 25565 ? host : `${host}:${state.value?.port}`);
const lanAddress = computed(() => (lanIp.value ? withPort(lanIp.value) : null));

async function load() {
  error.value = '';
  try {
    const status = await api.tunnelStatus();
    connected.value = status.connected;
    tunnel.value =
      status.linked && state.value?.tunnelEnabled ? await api.tunnelInfo(props.serverId) : null;
    linked.value = status.linked;
  } catch (e) {
    error.value = api.errorMessage(e);
  }
}

/** The connection comes and goes, and the address may take a minute. */
const poll = setInterval(async () => {
  if (!linked.value || working.value || document.hidden) return;
  try {
    connected.value = (await api.tunnelStatus()).connected;
    if (tunnel.value && !tunnel.value.address) tunnel.value = await api.tunnelInfo(props.serverId);
  } catch {
    // The next round tries again.
  }
}, 5000);

async function link() {
  await run(async () => {
    claim.value = await api.tunnelLinkStart();
    timer = setTimeout(check, 2000);
  });
}

/** Waits for the approval, which happens on playit's website. */
async function check() {
  if (!claim.value || gone) return;
  let status: Awaited<ReturnType<typeof api.tunnelLinkCheck>>;
  try {
    status = await api.tunnelLinkCheck(claim.value.code);
  } catch (e) {
    claim.value = null;
    error.value = api.errorMessage(e);
    return;
  }
  if (gone || !claim.value) return;
  if (status === 'waiting') {
    timer = setTimeout(check, 2000);
    return;
  }
  claim.value = null;
  if (status === 'linked') {
    await load();
    await enable();
  } else {
    error.value = status === 'rejected' ? t('friends.rejected') : t('friends.expired');
  }
}

function cancelLink() {
  clearTimeout(timer);
  claim.value = null;
}

async function change(action: () => Promise<unknown>, success?: string) {
  working.value = true;
  await run(action, success);
  await refreshStates();
  await load();
  working.value = false;
}

const enable = () => change(() => api.tunnelEnable(props.serverId), t('friends.enabled'));

async function disable() {
  const { confirmed } = await confirm({
    title: t('friends.disableTitle'),
    text: t('friends.disableText'),
    confirmLabel: t('friends.disable'),
    danger: true,
  });
  if (confirmed) await change(() => api.tunnelDisable(props.serverId));
}

async function unlink() {
  const { confirmed } = await confirm({
    title: t('friends.unlinkTitle'),
    text: t('friends.unlinkText'),
    confirmLabel: t('friends.unlink'),
    danger: true,
  });
  if (confirmed) await change(() => api.tunnelUnlink());
}

onMounted(async () => {
  void load();
  if (soulshale.value) void run(async () => (bedrockPort.value = (await api.bedrockStatus(props.serverId)).port));
  try {
    lanIp.value = await api.localAddress();
  } catch {
    // The section explains it when there is no network.
  }
});
onUnmounted(() => {
  gone = true;
  clearInterval(poll);
  clearTimeout(timer);
});
</script>

<template>
  <Notice v-if="!state?.ready && !state?.asleep" class="mb-5">{{ t('friends.notRunning') }}</Notice>

  <div :class="bedrock || soulshale ? 'grid gap-4' : 'grid gap-4 xl:grid-cols-2'">
    <PublicAddress v-model:address="publicAddress" :server-id="serverId" />
    <BedrockPlayers v-if="!bedrock && !soulshale" v-model:port="bedrockPort" :server-id="serverId" :address="publicAddress" :lan-ip="lanIp" />
  </div>

  <InviteFriends :server-id="serverId" :address="publicAddress" :other="tunnel?.address ?? null" />

  <section class="panel mt-4">
    <h2 class="panel-title">{{ t('friends.lanTitle') }}</h2>
    <p class="m-0 mb-4 mt-1 leading-relaxed text-secondary">{{ t('friends.lanText') }}</p>
    <BedrockAddress v-if="bedrock && lanIp && state" :host="lanIp" :port="state.port" />
    <template v-else-if="lanIp && lanAddress">
      <h3 v-if="bedrockPort" class="m-0 mb-2 text-sm font-semibold text-contrast">{{ t('friends.java') }}</h3>
      <CopyField :value="lanAddress" />
      <template v-if="bedrockPort && (publicAddress || soulshale)">
        <h3 class="m-0 mb-2 mt-5 text-sm font-semibold text-contrast">{{ t('friends.bedrock') }}</h3>
        <BedrockAddress :host="lanIp" :port="bedrockPort" />
        <p v-if="soulshale" class="field-hint">
          <template v-if="bedrockPort === state?.port">{{ t('friends.samePort', { port: bedrockPort }) }}</template>
          {{ t('bedrock.names') }}
        </p>
      </template>
    </template>
    <p v-else class="m-0 text-secondary">{{ t('friends.noNetwork') }}</p>
    <template v-if="!bedrock">
      <h3 class="m-0 mb-2 mt-5 text-sm font-semibold text-contrast">{{ t('friends.samePc') }}</h3>
      <CopyField :value="withPort('localhost')" />
    </template>
    <p v-if="soulshale" class="m-0 mt-5 text-sm leading-relaxed text-secondary">
      {{ t('friends.horizon') }}
      <button type="button" class="link-button" @click="run(() => api.openLink('horizon'))">{{ t('friends.horizonLink') }} <ExternalIcon class="size-icon-sm shrink-0" aria-hidden="true" /></button>
    </p>
  </section>

  <details v-if="!bedrock" class="panel mt-4" :open="state?.tunnelEnabled">
    <summary class="panel-title cursor-pointer rounded">
      {{ t('friends.playitTitle') }}
    </summary>
    <p class="m-0 mt-1 max-w-2xl leading-relaxed text-secondary">{{ t('friends.internetText') }}</p>

    <Notice v-if="error" kind="error" class="mt-4">
      {{ error }}
      <template #actions>
        <Button @click="load">{{ t('common.retry') }}</Button>
      </template>
    </Notice>

    <div v-if="claim" class="mt-4">
      <p class="m-0 flex items-center gap-2 font-semibold text-contrast" aria-live="polite">
        <SpinnerIcon class="size-icon-sm animate-spin text-brand" aria-hidden="true" />
        {{ t('friends.waiting') }}
      </p>
      <p class="m-0 mb-3 mt-1 text-secondary">{{ t('friends.waitingText') }}</p>
      <CopyField :value="claim.url" />
      <button type="button" class="link-button mt-3" @click="cancelLink">{{ t('common.cancel') }}</button>
    </div>

    <p v-else-if="linked === null && !error" class="m-0 mt-4 text-secondary">{{ t('common.loading') }}</p>

    <Button v-else-if="linked === false" type="colored" class="mt-4" @click="link">
      <GlobeIcon aria-hidden="true" /> {{ t('friends.link') }}
    </Button>

    <template v-else-if="linked">
      <template v-if="tunnel">
        <CopyField v-if="tunnel.address" :value="tunnel.address" primary class="mt-4" />
        <p v-else class="m-0 mt-4 text-secondary">{{ t('friends.assigning') }}</p>
        <p class="m-0 mt-2 text-sm text-secondary">
          {{ connected ? t('friends.connected') : t('friends.disconnected') }}
        </p>
        <Notice v-if="tunnel.problem" kind="warning" class="mt-3">
          {{ tunnel.problem === 'overLimit' ? t('friends.overLimit') : t('friends.switchedOff') }}
        </Notice>
      </template>
      <div class="mt-4 flex flex-wrap items-center gap-x-4 gap-y-2">
        <Button v-if="!tunnel || !connected" type="colored" :loading="working" @click="enable">
          <GlobeIcon aria-hidden="true" />
          {{ working ? t('friends.enabling') : tunnel ? t('friends.reconnect') : t('friends.enable') }}
        </Button>
        <Button v-if="tunnel" :loading="working" @click="disable">{{ t('friends.disable') }}</Button>
        <button type="button" class="link-button" @click="api.openLink('playit')">
          {{ t('friends.account') }} <ExternalIcon class="size-icon-sm shrink-0" aria-hidden="true" />
        </button>
        <button type="button" class="link-button" :disabled="working" @click="unlink">
          {{ t('friends.unlink') }}
        </button>
      </div>
    </template>
  </details>
</template>
