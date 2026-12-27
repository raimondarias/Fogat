<script setup lang="ts">
import { GlobeIcon, SearchIcon } from '@orbiont/assets';
import { computed, ref, watch } from 'vue';

import type { Deed, KnownPlayer } from '../../api';
import { useItems } from '../../composables/items';
import { formatMoment, isAddress } from '../../composables/players';
import { t, type TextKey } from '../../i18n';
import PlayerFace from './PlayerFace.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

/** `player` leaves only what was done to them, without saying whose it is. */
const props = defineProps<{ serverId: number; deeds: Deed[] | null; known?: KnownPlayer[]; player?: string }>();
// Only what is already there: opening the history downloads nothing.
const items = useItems(() => props.serverId);

const PAGE = 50;
const query = ref('');
const limit = ref(PAGE);
const found = computed(() => {
  const only = props.player?.toLowerCase();
  const text = query.value.trim().toLowerCase();
  return (props.deeds ?? []).filter((deed) => {
    const name = deed.player.toLowerCase();
    return only ? name === only : name.includes(text);
  });
});
watch(query, () => (limit.value = PAGE));

const uuidOf = (name: string) => props.known?.find((one) => one.name === name)?.uuid ?? null;

function sentence(deed: Deed): string {
  if (deed.action === 'ban' && deed.until) return t('history.banUntil', { date: formatMoment(deed.until) });
  return t(`history.${deed.action}` as TextKey);
}

function detail({ action, detail: text }: Deed): string {
  if (!text) return '';
  if (action === 'gameMode') return t(`value.${text}` as TextKey);
  if (action === 'teleport') return t('history.to', { name: text });
  if (action === 'removeItem') return items.name(text);
  if (action === 'give') {
    const [id = '', count = ''] = text.split(' ');
    return `${count} × ${items.name(id)}`;
  }
  if (action === 'levels') return Number(text) > 0 ? `+${text}` : text;
  return text;
}
</script>

<template>
  <div>
    <Input
      v-if="!player && deeds?.length"
      v-model="query"
      type="search" clearable :clear-label="t('common.clear')"
      :icon="SearchIcon"
      wrapper-class="mb-3 w-64"
      :aria-label="t('players.search')"
      :placeholder="t('players.search')"
    />
    <p v-if="!deeds" class="m-0 text-secondary" aria-live="polite">{{ t('common.loading') }}</p>
    <p v-else-if="!found.length" class="m-0 text-secondary" aria-live="polite">
      {{ query ? t('history.noResults') : t('history.empty') }}
    </p>
    <ul v-else class="panel m-0 list-none !py-1">
      <li v-for="(deed, index) in found.slice(0, limit)" :key="index" class="row !flex-nowrap">
        <template v-if="!player">
          <span v-if="isAddress(deed.player)" class="flex size-8 shrink-0 items-center justify-center" aria-hidden="true">
            <GlobeIcon class="size-icon-sm text-secondary" />
          </span>
          <PlayerFace v-else :name="deed.player" :uuid="uuidOf(deed.player)" :size="32" />
        </template>
        <span class="min-w-0 flex-1 break-words">
          <span class="block">
            <span v-if="!player" class="me-1.5 font-semibold text-contrast" dir="auto">{{ deed.player }}</span>
            <span :class="player ? 'font-semibold text-contrast' : ''">{{ sentence(deed) }}</span>
          </span>
          <span v-if="detail(deed)" class="block text-sm text-secondary">{{ detail(deed) }}</span>
        </span>
        <span class="shrink-0 text-end text-sm text-secondary">
          <span class="block">{{ formatMoment(deed.at) }}</span>
          <span v-if="deed.by" class="block">{{ t('history.by', { device: deed.by }) }}</span>
        </span>
      </li>
    </ul>
    <div v-if="found.length > limit" class="mt-3 flex justify-center">
      <Button @click="limit += PAGE">{{ t('history.more') }}</Button>
    </div>
  </div>
</template>
