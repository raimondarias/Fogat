<script setup lang="ts">
import { CheckIcon, CrownIcon, LockOpenIcon, LogOutIcon, MessageIcon, MoreVerticalIcon, XIcon } from '@orbiont/assets';
import { onMounted, ref, watch } from 'vue';

import { farAsk, type FarPlayer, type FarPlayerAction, type FarServer } from '../api';
import { confirm } from '../composables/feedback';
import { run } from '../composables/servers';
import { isBedrock } from '../composables/serverTabs';
import { formatDate, formatPlayed, t, tn } from '../i18n';
import MenuButton, { type MenuItem } from './MenuButton.vue';
import PlayerFace from './players/PlayerFace.vue';

const props = defineProps<{ device: number; server: FarServer }>();

const all = ref<FarPlayer[] | null>(null);
const working = ref(false);
async function load() {
  await run(async () => (all.value = (await farAsk<{ players: FarPlayer[] }>(props.device, { do: 'players', server: props.server.id })).players));
}
onMounted(load);
watch([() => props.server.players.join(), () => props.server.ready], load);

async function act(action: FarPlayerAction, name: string, text = '', done = t('players.done')) {
  working.value = true;
  await run(() => farAsk(props.device, { do: 'player', server: props.server.id, action, name, text }), done);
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
    { label: t(player.op ? 'phones.deed.deop' : 'phones.deed.op'), icon: CrownIcon, action: () => act(player.op ? 'deop' : 'op', name) },
    { label: t(player.whitelisted ? 'phones.deed.disallow' : 'phones.deed.allow'), icon: LockOpenIcon, action: () => act(player.whitelisted ? 'disallow' : 'allow', name) },
    // Bedrock has no list of banned players.
    ...(isBedrock(props.server.kind)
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
  <p class="m-0 text-secondary">{{ server.ready ? tn('players.online', server.players.length) : t('players.known') }}</p>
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
      <MenuButton boxed :label="t('serverMenu.label', { name: player.name })" :items="actions(player)" :disabled="working || (server.running && !server.ready)">
        <MoreVerticalIcon aria-hidden="true" />
      </MenuButton>
    </li>
  </ul>
</template>
