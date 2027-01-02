<script setup lang="ts">
import {
  ChevronRightIcon,
  CrownIcon,
  HistoryIcon,
  ListFilterIcon,
  LogOutIcon,
  MessageIcon,
  SearchIcon,
  UsersIcon,
} from '@orbiont/assets';
import { computed, onMounted, ref, watch } from 'vue';

import * as api from '../../api';
import type { Deed, KnownPlayer, PlayerEntry, PlayerList } from '../../api';
import FilterPills from '../../components/FilterPills.vue';
import AccessLists from '../../components/players/AccessLists.vue';
import HistoryList from '../../components/players/HistoryList.vue';
import PlayerFace from '../../components/players/PlayerFace.vue';
import PlayerWindow from '../../components/players/PlayerWindow.vue';
import TabBar from '../../components/TabBar.vue';
import { banLabel, usePlayerActions } from '../../composables/players';
import { run, useServer } from '../../composables/servers';
import { cannot, isBedrock, listsOf } from '../../composables/serverTabs';
import { formatDate, formatPlayed, t, tn } from '../../i18n';
import Input from '@fogat/ui/components/base/inputs/Input.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

const props = defineProps<{ serverId: number }>();
const { record, state } = useServer(() => props.serverId);
const bedrock = computed(() => isBedrock(record.value?.kind));

type Page = 'players' | 'lists' | 'history';
const page = ref<Page>('players');
const pages = computed(() => [
  { value: 'players' as const, label: t('tabs.players'), icon: UsersIcon },
  { value: 'lists' as const, label: t('players.lists'), icon: ListFilterIcon },
  { value: 'history' as const, label: t('players.history'), icon: HistoryIcon },
]);

const noEntries = (): Record<PlayerList, PlayerEntry[]> => ({
  whitelist: [],
  ops: [],
  bannedPlayers: [],
  bannedIps: [],
});
const known = ref<KnownPlayer[]>([]);
const entries = ref(noEntries());
const history = ref<Deed[] | null>(null);
/** Only the latest answer counts, also after changing of server. */
let request = 0;

async function load() {
  const current = ++request;
  const serverId = props.serverId;
  const wanted = listsOf(record.value?.kind);
  await run(async () => {
    const [players, deeds, ...lists] = await Promise.all([
      api.knownPlayers(serverId),
      api.playerHistory(serverId),
      ...wanted.map((list) => api.listPlayers(serverId, list)),
    ]);
    if (current !== request) return;
    known.value = players;
    history.value = deeds;
    const next = noEntries();
    wanted.forEach((list, index) => (next[list] = lists[index] ?? []));
    entries.value = next;
  });
}

const { working, message, kick } = usePlayerActions(
  () => props.serverId,
  () => void load(),
);

const isOnline = (name: string) =>
  Boolean(state.value?.players.some((one) => one.toLowerCase() === name.toLowerCase()));

type Filter = 'online' | 'ops' | 'allowed' | 'banned';
const MATCHES: Record<Filter, (player: KnownPlayer) => boolean> = {
  online: (player) => isOnline(player.name),
  ops: (player) => player.op,
  allowed: (player) => player.whitelisted,
  banned: (player) => player.banned,
};
const LIST_OF = { ops: 'ops', allowed: 'whitelist', banned: 'bannedPlayers' } as const;
const filters = ref<Filter[]>([]);
const options = computed(() =>
  (
    [
      ['online', t('players.filterOnline')],
      ['ops', t('players.ops')],
      ['allowed', t('players.whitelist')],
      ['banned', t('players.banned')],
    ] as const
  )
    .filter(([id]) => id === 'online' || listsOf(record.value?.kind).includes(LIST_OF[id]))
    .map(([id, label]) => ({ id: id as Filter, label, count: known.value.filter(MATCHES[id]).length })),
);
const query = ref('');
const shown = computed(() => {
  const text = query.value.trim().toLowerCase();
  return known.value.filter(
    (player) =>
      player.name.toLowerCase().includes(text) &&
      (!filters.value.length || filters.value.some((id) => MATCHES[id](player))),
  );
});

function meta(player: KnownPlayer): string {
  const seen = isOnline(player.name)
    ? t('players.isOnline')
    : player.lastSeen
      ? t('players.lastSeen', { date: formatDate(new Date(player.lastSeen).toISOString()) })
      : t('players.neverSeen');
  const played = player.playedMinutes ? t('players.played', { time: formatPlayed(player.playedMinutes) }) : '';
  return [seen, played].filter(Boolean).join(' · ');
}

/** The open profile. The last thing known stays if they leave every list. */
const selected = ref<KnownPlayer | null>(null);
const open = computed(
  () => selected.value && (known.value.find((one) => one.name === selected.value?.name) ?? selected.value),
);

watch(
  () => props.serverId,
  () => {
    selected.value = null;
    known.value = [];
    entries.value = noEntries();
    history.value = null;
    filters.value = [];
    query.value = '';
    void load();
  },
);
// Someone joined or left; or a ban may have ended meanwhile.
watch([() => state.value?.players.join(), () => state.value?.ready, page], () => void load());
onMounted(load);
</script>

<template>
  <TabBar v-model="page" :tabs="pages" :label="t('tabs.players')" />

  <section v-if="page === 'players'" class="mt-4">
    <p class="m-0 text-secondary">
      {{ state?.ready ? tn('players.online', state.players.length) : t('players.known') }}
    </p>
    <div v-if="known.length" class="mt-3 flex flex-wrap items-center gap-3">
      <FilterPills
        v-model="filters"
        class="min-w-0 flex-1"
        :options="options"
        :all="{ label: t('players.filterAll'), count: known.length }"
        :label="t('players.filters')"
      />
      <Input
        v-model="query"
        type="search" clearable :clear-label="t('common.clear')"
        :icon="SearchIcon"
        wrapper-class="w-56"
        :aria-label="t('players.search')"
        :placeholder="t('players.search')"
      />
    </div>
    <p v-if="!known.length" class="panel m-0 mt-3 text-secondary">{{ t('players.noneYet') }}</p>
    <p v-else-if="!shown.length" class="panel m-0 mt-3 text-secondary" aria-live="polite">{{ t('players.noResults') }}</p>
    <ul v-else class="panel m-0 mt-3 list-none !p-2">
      <li v-for="player in shown" :key="player.name" class="player">
        <button type="button" class="player-row" aria-haspopup="dialog" @click="selected = player">
          <PlayerFace :name="player.name" :uuid="player.uuid" :online="isOnline(player.name)" />
          <span class="min-w-0 flex-1">
            <span class="flex flex-wrap items-center gap-x-2 font-semibold text-contrast">
              <span class="break-all" dir="auto">{{ player.name }}</span>
              <span v-if="player.op" class="badge text-orange">
                <CrownIcon class="size-3.5" aria-hidden="true" /> {{ t('players.isOp') }}
              </span>
              <span v-if="player.banned" class="badge text-red">{{ banLabel(player) }}</span>
            </span>
            <span class="block text-sm text-secondary">{{ meta(player) }}</span>
          </span>
        </button>
        <template v-if="isOnline(player.name) && state?.ready">
          <Button
            v-if="!cannot(record?.kind, 'talk')"
            icon-only
            :disabled="working"
            :aria-label="t('players.messageTitle', { name: player.name })"
            :title="t('players.message')"
            @click="message(player.name)"
          >
            <MessageIcon class="size-icon-sm" aria-hidden="true" />
          </Button>
          <Button
            v-if="!cannot(record?.kind, 'kick')"
            icon-only
            :disabled="working"
            :aria-label="`${t('players.kick')}: ${player.name}`"
            :title="t('players.kick')"
            @click="kick(player.name)"
          >
            <LogOutIcon class="flip size-icon-sm" aria-hidden="true" />
          </Button>
        </template>
        <Button icon-only tabindex="-1" aria-hidden="true" @click="selected = player">
          <ChevronRightIcon class="flip size-icon-sm" />
        </Button>
      </li>
    </ul>
  </section>

  <section v-else-if="page === 'lists'" class="mt-4">
    <AccessLists
      :key="serverId"
      :server-id="serverId"
      :entries="entries"
      :known="known"
      :bedrock="bedrock"
      @changed="load"
    />
  </section>

  <section v-else class="mt-4">
    <HistoryList :key="serverId" :server-id="serverId" :deeds="history" :known="known" />
  </section>

  <PlayerWindow
    v-if="open"
    :key="`${serverId}|${open.name}`"
    :server-id="serverId"
    :player="open"
    :history="history"
    @close="selected = null"
    @changed="load"
  />
</template>

<style scoped>
.player {
  display: flex;
  align-items: center;
  gap: 0.25rem;
  border-radius: 0.75rem;
  padding-inline-end: 0.25rem;
  transition: background-color 0.12s;
}
.player:hover {
  background: var(--surface-3);
}
.player-row {
  display: flex;
  min-width: 0;
  flex: 1;
  align-items: center;
  gap: 0.875rem;
  border: 0;
  border-radius: 0.75rem;
  background: transparent;
  padding: 0.5rem 0.75rem;
  color: inherit;
  font: inherit;
  text-align: start;
  cursor: pointer;
}
.badge {
  display: inline-flex;
  align-items: center;
  gap: 0.25rem;
  font-size: 0.875rem;
  font-weight: 510;
}
</style>
