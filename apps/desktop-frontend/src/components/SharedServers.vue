<script setup lang="ts">
import { CheckIcon, CopyIcon, LinkIcon, LogOutIcon, RefreshCwIcon, UsersIcon, XIcon } from '@orbiont/assets';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { computed, onMounted, onUnmounted, ref, watch } from 'vue';

import * as api from '../api';
import type { SharedServer } from '../api';
import { hosts } from '../composables/devices';
import { confirm, toast } from '../composables/feedback';
import { privateValue } from '../composables/privacy';
import { copyText, run } from '../composables/servers';
import { openSettings, settingsSection } from '../composables/settingsWindow';
import { formatDate, t, type TextKey } from '../i18n';
import { softwareIcon } from '../softwareIcons';
import FarCards from './FarCards.vue';
import FarPhase from './FarPhase.vue';
import LinkJoin from './LinkJoin.vue';
import ModalWindow from './ModalWindow.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

/** What other people share with the Discord of the account of this PC. */
const linked = ref<string | null>(null);
const list = ref<api.SharedList | null>(null);
const failed = ref('');
const working = ref('');
const waiting = ref<{ name: string; number: string } | null>(null);

const invited = computed(() => list.value?.invitations.filter((one) => !one.accepted) ?? []);
/** Accepted, one group for each PC: it is let in once for all its servers. */
const groups = computed(() => {
  const accepted = list.value?.invitations.filter((one) => one.accepted) ?? [];
  return [...new Set(accepted.map((one) => one.room))].map((room) => {
    const servers = accepted.filter((one) => one.room === room);
    return { room, servers, name: servers[0]?.host ?? '', host: hosts.value.find((one) => one.room === room) };
  });
});

async function load() {
  failed.value = '';
  try {
    linked.value = (await api.publicOverview()).account?.discord ?? null;
    list.value = linked.value ? await api.sharedList(linked.value) : null;
  } catch (error) {
    failed.value = api.errorMessage(error);
  }
}
// The account is changed in a window over this page.
watch(settingsSection, (section) => section || void load());
// Someone may have taken it away, or given it.
watch(() => hosts.value.length, () => list.value && !waiting.value && void load());

const answer = (one: SharedServer, accept: boolean) =>
  run(async () => {
    working.value = one.id;
    try {
      list.value = await api.sharedAnswer(linked.value ?? '', one.id, accept);
    } finally {
      working.value = '';
    }
  });
async function accept(one: SharedServer) {
  if ((await answer(one, true)) && !hosts.value.some((host) => host.room === one.room)) await enter(one);
}
async function leave(one: SharedServer) {
  const { confirmed } = await confirm({
    title: t('shared.leaveTitle', { name: one.name }),
    text: t('shared.leaveText'),
    confirmLabel: t('shared.leave'),
    danger: true,
  });
  if (confirmed) await answer(one, false);
}

async function enter(one: SharedServer) {
  working.value = one.id;
  waiting.value = { name: one.host, number: '' };
  try {
    await api.sharedEnter(linked.value ?? '', one.id);
  } catch (error) {
    const why = String(error);
    if (why === 'hostOff' || why === 'hostRefused') toast('error', t(`shared.${why}`, { name: one.host }));
    else if (why !== 'cancelled') toast('error', api.errorMessage(error));
  }
  waiting.value = null;
  working.value = '';
}

const joining = ref(false);
/** It was accepted with a link: its PC lets them in without waiting. */
async function taken(next: api.SharedList, id: string) {
  joining.value = false;
  list.value = next;
  const one = next.invitations.find((other) => other.id === id);
  if (one) await enter(one);
}

const mayText = (one: SharedServer) =>
  one.may.length ? `${t('shared.may')} ${one.may.map((what) => t(`access.may.${what}` as TextKey)).join(', ')}` : t('shared.onlyLook');
const untilText = (one: SharedServer) => (one.until ? t('access.ends', { date: formatDate(new Date(one.until * 1000).toISOString()) }) : '');

let unlisten: UnlistenFn | undefined;
let gone = false;
onMounted(async () => {
  void load();
  const stop = await listen<{ number: string }>('shared-number', ({ payload }) => {
    if (waiting.value) waiting.value.number = payload.number;
  });
  if (gone) stop();
  else unlisten = stop;
});
onUnmounted(() => {
  gone = true;
  unlisten?.();
  if (waiting.value) void api.sharedCancel();
});
</script>

<template>
  <section class="mt-8" aria-labelledby="shared-title">
    <div class="flex flex-wrap items-center gap-3">
      <UsersIcon class="size-6 shrink-0 text-secondary" aria-hidden="true" />
      <div class="min-w-48 flex-1">
        <h2 id="shared-title" class="m-0 text-lg font-bold text-contrast">{{ t('shared.title') }}</h2>
        <p v-if="failed" class="m-0 text-sm text-red" role="alert">{{ failed }}</p>
        <p v-else-if="!linked" class="m-0 text-sm text-secondary">{{ t('shared.text') }}</p>
        <p v-else-if="list && !list.invitations.length" class="m-0 text-sm text-secondary">{{ t('shared.empty') }}</p>
      </div>
      <Button v-if="failed" @click="load"><RefreshCwIcon aria-hidden="true" /> {{ t('common.retry') }}</Button>
      <Button v-else-if="!linked" @click="openSettings('account')">{{ t('access.openAccount') }}</Button>
      <template v-else-if="list">
        <Button @click="copyText(list.person)"><CopyIcon aria-hidden="true" /> {{ t('shared.id') }}</Button>
        <Button type="colored" :disabled="Boolean(working)" @click="joining = true"><LinkIcon aria-hidden="true" /> {{ t('shared.haveLink') }}</Button>
      </template>
    </div>

    <ul v-if="invited.length" class="panel m-0 mt-4 list-none !py-2">
      <li v-for="one in invited" :key="one.id" class="row">
        <img :src="softwareIcon(one.kind)" alt="" class="size-10 shrink-0 object-contain" />
        <div class="min-w-48 flex-1">
          <p class="m-0 break-words font-semibold text-contrast" dir="auto">{{ one.name }}</p>
          <p class="m-0 text-sm text-secondary">{{ [t('shared.from', { name: privateValue(one.host) }), mayText(one), untilText(one)].filter(Boolean).join(' · ') }}</p>
        </div>
        <Button type="colored" :loading="working === one.id" :disabled="Boolean(working)" @click="accept(one)"><CheckIcon aria-hidden="true" /> {{ t('shared.accept') }}</Button>
        <Button :disabled="Boolean(working)" @click="answer(one, false)"><XIcon aria-hidden="true" /> {{ t('shared.decline') }}</Button>
      </li>
    </ul>

    <div v-for="group in groups" :key="group.room" class="mt-5">
      <div class="mb-3 flex flex-wrap items-center gap-3">
        <div class="min-w-40 flex-1">
          <h3 class="m-0 truncate font-semibold text-contrast" dir="auto">{{ t('shared.from', { name: privateValue(group.name) }) }}</h3>
          <FarPhase v-if="group.host" :phase="group.host.phase" :shared="privateValue(group.name)" class="text-secondary" aria-live="polite" />
        </div>
        <Button v-if="group.host && (group.host.phase === 'away' || group.host.phase === 'noNetwork')" @click="run(api.farRetry)">
          <RefreshCwIcon aria-hidden="true" /> {{ t('common.retry') }}
        </Button>
      </div>
      <FarCards v-if="group.host?.phase === 'online'" :device="group.host.id" />
      <ul class="m-0 list-none p-0" :class="group.host?.phase === 'online' ? 'mt-2' : 'panel !py-2'">
        <li v-for="one in group.servers" :key="one.id" class="row">
          <div class="min-w-48 flex-1">
            <p class="m-0 break-words font-semibold text-contrast" dir="auto">{{ one.name }}</p>
            <p class="m-0 text-sm text-secondary">{{ [mayText(one), untilText(one)].filter(Boolean).join(' · ') }}</p>
          </div>
          <Button v-if="!group.host" type="colored" :loading="working === one.id" :disabled="Boolean(working)" @click="enter(one)">{{ t('shared.open') }}</Button>
          <Button :disabled="Boolean(working)" @click="leave(one)"><LogOutIcon aria-hidden="true" /> {{ t('shared.leave') }}</Button>
        </li>
      </ul>
    </div>

    <LinkJoin v-if="joining && linked" :account="linked" @close="joining = false" @taken="taken" />
    <ModalWindow v-if="waiting" :title="t('shared.waitTitle', { name: waiting.name })" @close="api.sharedCancel()">
      <div class="p-6 text-center" aria-live="polite">
        <template v-if="waiting.number">
          <p class="m-0 text-secondary">{{ t('shared.waitText', { name: waiting.name }) }}</p>
          <p class="m-0 my-5 text-4xl font-bold tracking-widest text-contrast">{{ waiting.number }}</p>
        </template>
        <p class="m-0 text-secondary">{{ t('shared.waiting') }}</p>
        <Button class="mt-5" @click="api.sharedCancel()">{{ t('common.cancel') }}</Button>
      </div>
    </ModalWindow>
  </section>
</template>
