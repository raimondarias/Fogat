<script setup lang="ts">
import { CheckCircleIcon, CrownIcon, GlobeIcon, LockIcon, PlusIcon, XIcon } from '@orbiont/assets';
import { type Component, computed, ref, watch } from 'vue';

import * as api from '../../api';
import type { KnownPlayer, PlayerEntry, PlayerList } from '../../api';
import { formatMoment, usePlayerActions } from '../../composables/players';
import { refreshStates, useServer } from '../../composables/servers';
import { isChorus, listsOf } from '../../composables/serverTabs';
import { t, type TextKey } from '../../i18n';
import Switch from '../Switch.vue';
import TabBar from '../TabBar.vue';
import PlayerFace from './PlayerFace.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

const props = defineProps<{
  serverId: number;
  entries: Record<PlayerList, PlayerEntry[]>;
  known: KnownPlayer[];
  bedrock: boolean;
}>();
const emit = defineEmits<{ changed: [] }>();
const { record, state } = useServer(() => props.serverId);
const { working, blocked, change, setList } = usePlayerActions(
  () => props.serverId,
  () => emit('changed'),
);

const LISTS: Record<PlayerList, { label: TextKey; hint: TextKey; empty: TextKey; icon: Component }> = {
  whitelist: { label: 'players.whitelist', hint: 'players.whitelistHint', empty: 'players.whitelistEmpty', icon: CheckCircleIcon },
  ops: { label: 'players.ops', hint: 'players.opsHint', empty: 'players.opsEmpty', icon: CrownIcon },
  bannedPlayers: { label: 'players.banned', hint: 'players.bannedHint', empty: 'players.bannedEmpty', icon: LockIcon },
  bannedIps: { label: 'players.bannedIps', hint: 'players.bannedIpsHint', empty: 'players.bannedEmpty', icon: GlobeIcon },
};
/** Each server has its own: without bans, whoever must not come in stays off the allowed list. */
const tabs = computed(() =>
  listsOf(record.value?.kind)
    .map((value) => ({ value, label: t(LISTS[value].label), count: props.entries[value].length, icon: LISTS[value].icon })),
);

const current = ref<PlayerList>(listsOf(record.value?.kind)[0] ?? 'ops');
const name = ref('');
const reason = ref('');
const isBan = computed(() => current.value === 'bannedPlayers' || current.value === 'bannedIps');

const untilOf = (entry: PlayerEntry) =>
  current.value === 'bannedPlayers'
    ? props.known.find((one) => one.name === entry.name)?.bannedUntil
    : null;
const uuidOf = (entry: PlayerEntry) =>
  entry.uuid ?? props.known.find((one) => one.name === entry.name)?.uuid ?? null;

async function add() {
  const value = name.value.trim();
  if (!value) return;
  if (await setList(value, current.value, true, reason.value)) {
    name.value = '';
    reason.value = '';
  }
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
</script>

<template>
  <TabBar v-model="current" :tabs="tabs" :label="t('players.lists')" />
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
    <p v-if="isChorus(record?.kind)" class="-mt-2 mb-4 text-sm text-secondary">{{ t('chorus.ops') }}</p>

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
      <li v-for="entry in entries[current]" :key="entry.name" class="row !flex-nowrap">
        <span v-if="current === 'bannedIps'" class="flex size-8 shrink-0 items-center justify-center" aria-hidden="true">
          <GlobeIcon class="size-icon-sm text-secondary" />
        </span>
        <PlayerFace v-else :name="entry.name" :uuid="uuidOf(entry)" :size="32" />
        <span class="min-w-0 flex-1 break-words font-medium text-contrast">
          {{ entry.name }}
          <span v-if="entry.reason" class="block text-sm font-normal text-secondary" dir="auto">{{ entry.reason }}</span>
          <span v-if="untilOf(entry)" class="block text-sm font-normal text-secondary">
            {{ t('players.bannedUntil', { date: formatMoment(untilOf(entry)!) }) }}
          </span>
        </span>
        <Button
          icon-only
          :disabled="working || blocked"
          :aria-label="t('players.remove', { name: entry.name })"
          :title="t('players.remove', { name: entry.name })"
          @click="setList(entry.name, current, false)"
        >
          <XIcon class="size-icon-sm" aria-hidden="true" />
        </Button>
      </li>
    </ul>
    <p v-else class="m-0 mt-4 text-secondary">{{ t(LISTS[current].empty) }}</p>
  </div>
</template>
