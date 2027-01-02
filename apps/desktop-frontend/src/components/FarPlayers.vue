<script setup lang="ts">
import { CheckIcon, CrownIcon, LockOpenIcon, LogOutIcon, MessageIcon, MoreVerticalIcon, XIcon } from '@orbiont/assets';
import { computed, onMounted, ref, watch } from 'vue';

import * as api from '../api';
import { farAsk, type FarPlayer, type FarPlayerAction } from '../api';
import { may, useFar } from '../composables/devices';
import { confirm } from '../composables/feedback';
import { run, useServer } from '../composables/servers';
import { listsOf } from '../composables/serverTabs';
import { deviceOf, serverOf } from '../farCalls';
import { formatDate, formatPlayed, t, tn } from '../i18n';
import MenuButton, { type MenuItem } from './MenuButton.vue';
import PlayerFace from './players/PlayerFace.vue';
import Switch from './Switch.vue';

const props = defineProps<{ serverId: number }>();
const { record, state } = useServer(() => props.serverId);
const { online } = useFar(() => props.serverId);
const [device, server] = [deviceOf(props.serverId), serverOf(props.serverId)];
const handles = computed(() => may(props.serverId, 'players'));
/** An operator can run any command from inside the game. */
const names = computed(() => may(props.serverId, 'players', 'command'));

const all = ref<FarPlayer[] | null>(null);
const whitelist = ref(false);
const working = ref(false);
/** While it starts it neither reads its files nor takes commands. */
const blocked = computed(() => Boolean(state.value?.running && !state.value.ready));
async function load() {
  await run(async () => {
    const found = await farAsk<{ players: FarPlayer[]; whitelist: boolean }>(device, { do: 'players', server });
    all.value = found.players;
    whitelist.value = found.whitelist;
  });
}
onMounted(load);
watch([() => state.value?.players.join(), () => state.value?.ready], () => online.value && load());

async function act(action: FarPlayerAction, name: string, text = '', done = t('players.done')) {
  working.value = true;
  await run(() => farAsk(device, { do: 'player', server, action, name, text }), done);
  working.value = false;
  await load();
}
async function setWhitelist(on: boolean) {
  working.value = true;
  await run(() => api.setWhitelist(props.serverId, on));
  working.value = false;
  await load();
}
async function message(name: string) {
  const { confirmed, text } = await confirm({
    title: t('players.messageTitle', { name }),
    text: '',
    confirmLabel: t('console.send'),
    input: { label: t('players.messageLabel'), value: '' },
  });
  if (confirmed && text.trim()) await act('message', name, text.trim(), t('players.messageSent'));
}
async function remove(name: string, action: 'kick' | 'ban') {
  const { confirmed, text } = await confirm({
    title: t(`players.${action}Title`, { name }),
    text: t(`players.${action}Text`),
    confirmLabel: t(`players.${action}`),
    danger: true,
    input: { label: t('players.reason'), value: '', optional: true },
  });
  if (confirmed) await act(action, name, text.trim(), action === 'kick' ? t('players.kicked', { name }) : undefined);
}

function actions(player: FarPlayer): MenuItem[] {
  const { name } = player;
  return [
    ...(player.online
      ? [
          { label: t('players.message'), icon: MessageIcon, action: () => message(name) },
          { label: t('players.kick'), icon: LogOutIcon, action: () => remove(name, 'kick') },
        ]
      : []),
    ...(names.value ? [{ label: t(player.op ? 'phones.deed.deop' : 'phones.deed.op'), icon: CrownIcon, action: () => act(player.op ? 'deop' : 'op', name) }] : []),
    { label: t(player.whitelisted ? 'phones.deed.disallow' : 'phones.deed.allow'), icon: LockOpenIcon, action: () => act(player.whitelisted ? 'disallow' : 'allow', name) },
    // Bedrock has no list of banned players.
    ...(!listsOf(record.value?.kind).includes('bannedPlayers')
      ? []
      : [
          player.banned
            ? { label: t('players.unban'), icon: CheckIcon, separated: true, action: () => act('pardon', name) }
            : { label: t('players.ban'), icon: XIcon, danger: true, separated: true, action: () => remove(name, 'ban') },
        ]),
  ];
}
function meta(player: FarPlayer): string {
  const seen = player.online
    ? t('players.isOnline')
    : player.lastSeen
      ? t('players.lastSeen', { date: formatDate(new Date(player.lastSeen).toISOString()) })
      : t('players.neverSeen');
  return [seen, player.playedMinutes ? t('players.played', { time: formatPlayed(player.playedMinutes) }) : ''].filter(Boolean).join(' · ');
}
</script>

<template>
  <p class="m-0 text-secondary">{{ state?.ready ? tn('players.online', state.players.length) : t('players.known') }}</p>
  <Switch v-if="all && handles" class="mt-4" :model-value="whitelist" :label="t('players.whitelistSwitch')" :hint="t('players.whitelistHint')" :disabled="working || blocked" @update:model-value="setWhitelist" />
  <p v-if="all && !all.length" class="panel mt-4 text-secondary">{{ t('players.noneYet') }}</p>
  <ul v-else-if="all" class="m-0 mt-3 flex list-none flex-col gap-2 p-0">
    <li v-for="player in all" :key="player.name" class="panel flex items-center gap-3 !py-3">
      <PlayerFace :name="player.name" :uuid="player.uuid" :online="player.online" />
      <div class="min-w-0 flex-1">
        <p class="m-0 truncate font-semibold text-contrast" dir="auto">{{ player.name }}</p>
        <p class="m-0 text-sm text-secondary">{{ meta(player) }}</p>
      </div>
      <span v-if="player.op" class="text-sm text-brand">{{ t('players.isOp') }}</span>
      <span v-if="player.banned" class="text-sm text-red">{{ t('players.isBanned') }}</span>
      <MenuButton v-if="handles" boxed :label="t('serverMenu.label', { name: player.name })" :items="actions(player)" :disabled="working || blocked">
        <MoreVerticalIcon aria-hidden="true" />
      </MenuButton>
    </li>
  </ul>
</template>
