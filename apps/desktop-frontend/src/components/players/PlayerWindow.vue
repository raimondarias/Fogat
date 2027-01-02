<script setup lang="ts">
import { CopyIcon, HeartIcon, HistoryIcon, PackageClosedIcon, SlidersHorizontalIcon } from '@orbiont/assets';
import { computed, onBeforeUnmount, ref, watch } from 'vue';

import * as api from '../../api';
import type { Deed, KnownPlayer, PlayerState } from '../../api';
import { banLabel, usePlayerActions } from '../../composables/players';
import { copyText, run, useServer } from '../../composables/servers';
import { isBedrock, showsInventory } from '../../composables/serverTabs';
import { useSkin } from '../../composables/skins';
import { formatDate, formatPlayed, t } from '../../i18n';
import ModalWindow from '../ModalWindow.vue';
import TabBar from '../TabBar.vue';
import HistoryList from './HistoryList.vue';
import PlayerFace from './PlayerFace.vue';
import PlayerInventory from './PlayerInventory.vue';
import PlayerModeration from './PlayerModeration.vue';
import PlayerSummary from './PlayerSummary.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

const props = defineProps<{ serverId: number; player: KnownPlayer; history: Deed[] | null }>();
const emit = defineEmits<{ close: []; changed: [] }>();
const { record, state: server } = useServer(() => props.serverId);
const bedrock = computed(() => isBedrock(record.value?.kind));
const actions = usePlayerActions(
  () => props.serverId,
  () => emit('changed'),
);

const online = computed(() =>
  Boolean(server.value?.players.some((one) => one.toLowerCase() === props.player.name.toLowerCase())),
);
const connected = computed(() => online.value && Boolean(server.value?.ready));
const skin = useSkin(() => props.player);

type Tab = 'summary' | 'inventory' | 'moderation' | 'history';
const tab = ref<Tab>('summary');
const tabs = computed(() =>
  [
    { value: 'summary' as const, label: t('players.summary'), icon: HeartIcon },
    { value: 'inventory' as const, label: t('players.inventory'), icon: PackageClosedIcon },
    { value: 'moderation' as const, label: t('players.moderation'), icon: SlidersHorizontalIcon },
    { value: 'history' as const, label: t('players.history'), icon: HistoryIcon },
  ].filter(({ value }) => value !== 'inventory' || showsInventory(record.value?.kind)),
);

/** Every read asks the server to save: not more often than this. */
const EVERY_MS = 15_000;
const data = ref<PlayerState | null>(null);
const loaded = ref(false);
const reading = ref(false);
const failure = ref('');
/** The read or change in course: never two at once. */
let current: Promise<void> | null = null;
let readAt = 0;
let timer = 0;
let closed = false;
const watched = computed(() => tab.value === 'summary' || tab.value === 'inventory');

function schedule() {
  clearTimeout(timer);
  // Bedrock stops its saves for a moment to be read: only when it is asked to.
  if (closed || bedrock.value || !watched.value || !connected.value) return;
  timer = window.setTimeout(() => void read(), Math.max(0, readAt + EVERY_MS - Date.now()));
}

function queue(action: () => Promise<void>): Promise<void> {
  reading.value = true;
  current = action().finally(() => {
    current = null;
    reading.value = false;
    readAt = Date.now();
    loaded.value = true;
    schedule();
  });
  return current;
}

function read(): Promise<void> {
  if (current) return current;
  return queue(async () => {
    const { uuid, name } = props.player;
    try {
      data.value = uuid ? await api.playerState(props.serverId, name, uuid) : null;
      failure.value = '';
    } catch (error) {
      failure.value = api.errorMessage(error);
    }
  });
}

async function removeItem(place: api.ItemPlace, slot: number, item: string) {
  while (current) await current;
  const { uuid, name } = props.player;
  if (!uuid) return;
  await queue(async () => {
    await run(async () => {
      data.value = await api.removePlayerItem(props.serverId, name, uuid, place, slot, item);
    }, t('players.itemRemoved'));
  });
  emit('changed');
}

watch(
  watched,
  (on) => {
    if (on && !loaded.value) void read();
    else schedule();
  },
  { immediate: true },
);
// Joining or leaving changes what is saved.
watch(connected, () => {
  if (watched.value) void (current ?? Promise.resolve()).then(read);
});
onBeforeUnmount(() => {
  closed = true;
  clearTimeout(timer);
});

const facts = computed(() => {
  const mode = data.value?.gameMode;
  const { lastSeen, playedMinutes } = props.player;
  return [
    mode ? [t('players.gameModeLabel'), t(`value.${mode}`)] : null,
    lastSeen ? [t('players.lastSeenLabel'), formatDate(new Date(lastSeen).toISOString(), true)] : null,
    playedMinutes ? [t('players.playedLabel'), formatPlayed(playedMinutes)] : null,
    data.value?.firstSeen
      ? [t('players.firstSeenLabel'), formatDate(new Date(data.value.firstSeen).toISOString())]
      : null,
  ].filter((fact): fact is string[] => fact !== null);
});
</script>

<template>
  <ModalWindow :title="player.name" large @close="emit('close')">
    <template #icon><PlayerFace :name="player.name" :uuid="player.uuid" :online="online" /></template>
    <div class="flex min-h-0 flex-1">
      <aside class="flex w-52 shrink-0 flex-col gap-3 overflow-y-auto border-0 border-e border-solid border-surface-5 bg-surface-2 p-4">
        <div class="flex h-48 shrink-0 items-center justify-center">
          <img v-if="skin" :src="skin.body" alt="" class="h-48 w-28 object-contain" style="image-rendering: pixelated" />
          <PlayerFace v-else :name="player.name" :uuid="player.uuid" :size="96" />
        </div>
        <p class="m-0 text-center">
          <span class="block break-all text-base font-bold text-contrast" dir="auto">{{ player.name }}</span>
          <span class="text-sm" :class="online ? 'text-green' : 'text-secondary'">
            {{ online ? t('players.isOnline') : t('players.offline') }}
          </span>
          <span v-if="player.banned" class="block text-sm text-red">{{ banLabel(player) }}</span>
        </p>
        <dl class="m-0 flex flex-col gap-2 text-sm">
          <div v-if="player.uuid">
            <dt class="text-secondary">{{ bedrock ? 'XUID' : 'UUID' }}</dt>
            <dd class="m-0 flex items-start gap-1">
              <code class="min-w-0 flex-1 select-all break-all font-mono text-contrast">{{ player.uuid }}</code>
              <Button
                icon-only size="xs"
                :aria-label="`${t('common.copy')}: ${bedrock ? 'XUID' : 'UUID'}`"
                :title="t('common.copy')"
                @click="copyText(player.uuid)"
              >
                <CopyIcon aria-hidden="true" />
              </Button>
            </dd>
          </div>
          <div v-for="[label, value] in facts" :key="label">
            <dt class="text-secondary">{{ label }}</dt>
            <dd class="m-0 text-contrast">{{ value }}</dd>
          </div>
        </dl>
      </aside>
      <div class="flex min-w-0 flex-1 flex-col">
        <div class="px-5 pt-4">
          <TabBar v-model="tab" :tabs="tabs" :label="player.name" />
        </div>
        <div role="tabpanel" tabindex="0" class="min-h-0 flex-1 overflow-y-auto p-5">
          <PlayerSummary
            v-if="tab === 'summary'"
            :player="player"
            :kind="record?.kind"
            :state="data"
            :loaded="loaded"
            :failure="failure"
            :disabled="actions.working.value || actions.blocked.value"
            :blocked="actions.blocked.value"
            @retry="read"
            @set-list="(list, on) => actions.setList(player.name, list, on)"
          />
          <PlayerInventory
            v-else-if="tab === 'inventory'"
            :server-id="serverId"
            :state="data"
            :loaded="loaded"
            :reading="reading"
            :failure="failure"
            :connected="connected"
            @refresh="read"
            @remove="removeItem"
          />
          <PlayerModeration
            v-else-if="tab === 'moderation'"
            :server-id="serverId"
            :player="player"
            :connected="connected"
            :bedrock="bedrock"
            @changed="emit('changed')"
          />
          <HistoryList v-else :server-id="serverId" :deeds="history" :player="player.name" />
        </div>
      </div>
    </div>
  </ModalWindow>
</template>
