<script setup lang="ts">
import { ChevronDownIcon, CrownIcon, PlusIcon, SearchIcon, XIcon } from '@orbiont/assets';
import { computed, onMounted, ref, watch } from 'vue';

import * as api from '../../api';
import type { KnownPlayer, PlayerEntry, PlayerList } from '../../api';
import Select from '../../components/Select.vue';
import Switch from '../../components/Switch.vue';
import TabBar from '../../components/TabBar.vue';
import { ask, confirm } from '../../composables/feedback';
import { refreshStates, run, useServer } from '../../composables/servers';
import { isBedrock } from '../../composables/serverTabs';
import { formatDate, formatPlayed, t, tn, type TextKey } from '../../i18n';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

const props = defineProps<{ serverId: number }>();
const { record, state } = useServer(() => props.serverId);

const LISTS: Record<PlayerList, { label: TextKey; hint: TextKey; empty: TextKey }> = {
  whitelist: { label: 'players.whitelist', hint: 'players.whitelistHint', empty: 'players.whitelistEmpty' },
  ops: { label: 'players.ops', hint: 'players.opsHint', empty: 'players.opsEmpty' },
  bannedPlayers: { label: 'players.banned', hint: 'players.bannedHint', empty: 'players.bannedEmpty' },
  bannedIps: { label: 'players.bannedIps', hint: 'players.bannedIpsHint', empty: 'players.bannedEmpty' },
};
/** Bedrock's server has no bans: whoever must not come in stays off the allowed list. */
const bedrock = computed(() => isBedrock(record.value?.kind));
const names = computed(() =>
  (Object.keys(LISTS) as PlayerList[]).filter((list) => !bedrock.value || list === 'whitelist' || list === 'ops'),
);

const current = ref<PlayerList>('whitelist');
const entries = ref<Record<PlayerList, PlayerEntry[]>>({
  whitelist: [],
  ops: [],
  bannedPlayers: [],
  bannedIps: [],
});
const name = ref('');
const reason = ref('');
const working = ref(false);
const isBan = computed(() => current.value === 'bannedPlayers' || current.value === 'bannedIps');
const tabs = computed(() =>
  names.value.map((value) => ({ value, label: t(LISTS[value].label), count: entries.value[value].length })),
);
/** While it starts, a server neither reads its files nor takes commands. */
const blocked = computed(() => Boolean(state.value?.running && !state.value.ready));

const known = ref<KnownPlayer[]>([]);
const filter = ref('');
const expanded = ref('');
const shown = computed(() =>
  known.value.filter((p) => p.name.toLowerCase().includes(filter.value.trim().toLowerCase())),
);
const modes = computed(() => [
  { value: '', label: t('players.gameMode') },
  ...['survival', 'creative', 'adventure', 'spectator'].map((value) => ({
    value,
    label: t(`value.${value}` as TextKey),
  })),
]);

/** Turns one of the lists on or off for a player. */
async function setList(player: KnownPlayer, list: PlayerList, on: boolean) {
  await change(async () => {
    entries.value[list] = on
      ? await api.addPlayer(props.serverId, list, player.name)
      : await api.removePlayer(props.serverId, list, player.name);
  });
  known.value = await api.knownPlayers(props.serverId).catch(() => known.value);
}

async function ban(player: KnownPlayer) {
  if (player.banned) return setList(player, 'bannedPlayers', false);
  const { confirmed } = await confirm({
    title: t('players.banTitle', { name: player.name }),
    text: t('players.banText'),
    confirmLabel: t('players.ban'),
    danger: true,
  });
  if (confirmed) await setList(player, 'bannedPlayers', true);
}

async function kick(player: KnownPlayer) {
  const { confirmed } = await confirm({
    title: t('players.kickTitle', { name: player.name }),
    text: t('players.kickText'),
    confirmLabel: t('players.kick'),
    danger: true,
  });
  if (!confirmed) return;
  await change(() => api.playerAction(props.serverId, 'kick', player.name, ''));
}

async function message(player: KnownPlayer) {
  const text = await ask({
    title: t('players.messageTitle', { name: player.name }),
    label: t('players.messageLabel'),
    confirmLabel: t('console.send'),
  });
  if (text) await run(() => api.playerAction(props.serverId, 'message', player.name, text), t('players.messageSent'));
}

async function setMode(player: KnownPlayer, mode: string) {
  if (!mode) return;
  await run(
    () => api.playerAction(props.serverId, 'gameMode', player.name, mode),
    t('players.modeSet', { name: player.name, mode: t(`value.${mode}` as TextKey) }),
  );
}

async function load() {
  await run(async () => {
    known.value = await api.knownPlayers(props.serverId);
    const wanted = names.value;
    const lists = await Promise.all(wanted.map((list) => api.listPlayers(props.serverId, list)));
    wanted.forEach((list, index) => (entries.value[list] = lists[index] ?? []));
  });
}

async function change(action: () => Promise<unknown>) {
  working.value = true;
  const done = await run(action);
  working.value = false;
  return done;
}

async function add() {
  const list = current.value;
  const value = name.value.trim();
  if (!value) return;
  const done = await change(async () => {
    entries.value[list] = await api.addPlayer(props.serverId, list, value, reason.value);
  });
  if (done) {
    name.value = '';
    reason.value = '';
  }
}

function remove(player: string) {
  const list = current.value;
  return change(async () => {
    entries.value[list] = await api.removePlayer(props.serverId, list, player);
  });
}

function toggleWhitelist(enabled: boolean) {
  return change(async () => {
    await api.setWhitelist(props.serverId, enabled);
    await refreshStates();
  });
}

watch(current, () => {
  name.value = '';
  reason.value = '';
});
// Someone joined or left.
watch(
  () => state.value?.players.join(),
  async () => {
    known.value = await api.knownPlayers(props.serverId).catch(() => known.value);
  },
);
onMounted(load);
</script>

<template>
  <section>
    <div class="flex flex-wrap items-center gap-3">
      <p class="m-0 min-w-40 flex-1 text-secondary">
        {{ state?.ready ? tn('players.online', state.players.length) : t('players.known') }}
      </p>
      <Input
        v-if="known.length > 5"
        v-model="filter"
        type="search" clearable :clear-label="t('common.clear')"
        :icon="SearchIcon"
        wrapper-class="w-64"
        :aria-label="t('players.search')"
        :placeholder="t('players.search')"
      />
    </div>
    <p v-if="!known.length" class="panel m-0 mt-3 text-secondary">{{ t('players.noneYet') }}</p>
    <ul v-else class="panel m-0 mt-3 list-none !p-2">
      <li v-for="player in shown" :key="player.name" class="player" :class="expanded === player.name ? 'player-open' : ''">
        <button
          type="button"
          class="player-row"
          :aria-expanded="expanded === player.name"
          @click="expanded = expanded === player.name ? '' : player.name"
        >
          <span class="avatar" :class="player.online ? 'avatar-online' : ''" aria-hidden="true">{{ player.name[0] }}</span>
          <span class="min-w-0 flex-1">
            <span class="flex flex-wrap items-center gap-2 font-semibold text-contrast">
              {{ player.name }}
              <CrownIcon v-if="player.op" class="size-icon-sm text-orange" :aria-label="t('players.isOp')" />
              <span v-if="player.banned" class="text-sm font-medium text-red">{{ t('players.isBanned') }}</span>
            </span>
            <span class="block text-sm text-secondary">
              {{
                [
                  player.online
                    ? t('players.isOnline')
                    : player.lastSeen
                      ? t('players.lastSeen', { date: formatDate(new Date(player.lastSeen).toISOString()) })
                      : t('players.neverSeen'),
                  player.playedMinutes ? t('players.played', { time: formatPlayed(player.playedMinutes) }) : '',
                ]
                  .filter(Boolean)
                  .join(' · ')
              }}
            </span>
          </span>
          <ChevronDownIcon class="size-icon-sm shrink-0 text-secondary transition-transform" :class="expanded === player.name ? 'rotate-180' : ''" aria-hidden="true" />
        </button>
        <div v-if="expanded === player.name" class="player-actions">
          <div class="grid grid-cols-2 gap-x-8 gap-y-3">
            <Switch :model-value="player.op" :label="t('players.opSwitch')" :disabled="working || blocked" @update:model-value="setList(player, 'ops', $event)" />
            <Switch :model-value="player.whitelisted" :label="t('players.allowSwitch')" :disabled="working || blocked" @update:model-value="setList(player, 'whitelist', $event)" />
          </div>
          <div class="mt-4 flex flex-wrap items-center gap-2">
            <template v-if="player.online && state?.ready">
              <Button :disabled="working" @click="message(player)">{{ t('players.message') }}</Button>
              <Select class="w-44" model-value="" :options="modes" :aria-label="t('players.gameMode')" @update:model-value="setMode(player, $event)" />
              <Button :disabled="working" @click="kick(player)">{{ t('players.kick') }}</Button>
            </template>
            <Button v-if="!bedrock" type="outlined" :color="player.banned ? 'brand' : 'red'" :disabled="working || blocked" @click="ban(player)">
              {{ player.banned ? t('players.unban') : t('players.ban') }}
            </Button>
          </div>
        </div>
      </li>
    </ul>
  </section>

  <h3 class="m-0 mb-3 mt-8 text-base font-bold text-contrast">{{ t('players.lists') }}</h3>
  <section>
    <TabBar v-model="current" :tabs="tabs" :label="t('tabs.players')" />
    <div class="panel mt-3">
      <Switch
        v-if="current === 'whitelist'"
        class="mb-5"
        :model-value="state?.whitelist ?? false"
        :label="t('players.whitelistSwitch')"
        :hint="t('players.whitelistHint')"
        :disabled="working || blocked"
        @update:model-value="toggleWhitelist"
      />
      <p v-else class="m-0 mb-4 text-secondary">{{ t(LISTS[current].hint) }}</p>
      <p v-if="bedrock" class="-mt-2 mb-4 text-sm text-secondary">{{ t('players.xbox') }}</p>

      <form class="flex flex-wrap gap-2" @submit.prevent="add">
        <Input
          v-model="name"
          wrapper-class="min-w-44 flex-1"
          :aria-label="current === 'bannedIps' ? t('players.ip') : t('players.name')"
          :placeholder="current === 'bannedIps' ? '203.0.113.10' : t('players.name')"
          :disabled="blocked"
          autocomplete="off"
          :spellcheck="false"
        />
        <Input
          v-if="isBan"
          v-model="reason"
          wrapper-class="min-w-44 flex-1"
          :aria-label="t('players.reason')"
          :placeholder="t('players.reason')"
          :disabled="blocked"
        />
        <Button native-type="submit" :loading="working" :disabled="blocked || !name.trim()">
          <PlusIcon aria-hidden="true" /> {{ isBan ? t('players.ban') : t('players.add') }}
        </Button>
      </form>
      <p v-if="blocked" class="field-hint">{{ t('players.blocked') }}</p>

      <ul v-if="entries[current].length" class="m-0 mt-3 list-none p-0">
        <li v-for="entry in entries[current]" :key="entry.name" class="row">
          <span class="min-w-0 flex-1 break-words font-medium text-contrast">
            {{ entry.name }}
            <span v-if="entry.reason" class="block text-sm font-normal text-secondary">{{ entry.reason }}</span>
          </span>
          <button
            type="button"
            class="icon-button disabled:opacity-50"
            :disabled="working || blocked"
            :aria-label="t('players.remove', { name: entry.name })"
            :title="t('players.remove', { name: entry.name })"
            @click="remove(entry.name)"
          >
            <XIcon class="size-icon-sm" aria-hidden="true" />
          </button>
        </li>
      </ul>
      <p v-else class="m-0 mt-4 text-secondary">{{ t(LISTS[current].empty) }}</p>
    </div>
  </section>
</template>

<style scoped>
.player {
  border-radius: 0.75rem;
  transition: background-color 0.12s;
}
.player:hover,
.player-open {
  background: var(--surface-3);
}
.player-row {
  display: flex;
  width: 100%;
  align-items: center;
  gap: 0.875rem;
  border: 0;
  border-radius: 0.75rem;
  background: transparent;
  padding: 0.625rem 0.75rem;
  color: inherit;
  font: inherit;
  text-align: left;
  cursor: pointer;
}
.player-row:focus-visible {
  outline: none;
  box-shadow: 0 0 0 4px var(--brand-shadow);
}
.player-actions {
  padding: 0.5rem 0.75rem 1rem 3.75rem;
  animation: appear 0.16s ease-out;
}
.avatar {
  position: relative;
  display: flex;
  width: 2.25rem;
  height: 2.25rem;
  flex-shrink: 0;
  align-items: center;
  justify-content: center;
  border-radius: 0.5rem;
  background: var(--surface-5);
  color: var(--color-text-primary);
  font-weight: 590;
  text-transform: uppercase;
}
.avatar-online::after {
  position: absolute;
  right: -0.2rem;
  bottom: -0.2rem;
  width: 0.7rem;
  height: 0.7rem;
  border: 2px solid var(--surface-2);
  border-radius: 999px;
  background: var(--color-green);
  content: '';
}
</style>
