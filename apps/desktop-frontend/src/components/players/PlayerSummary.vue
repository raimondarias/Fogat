<script setup lang="ts">
import { CopyIcon } from '@orbiont/assets';
import { computed } from 'vue';

import type { KnownPlayer, PlayerList, PlayerState } from '../../api';
import { copyText } from '../../composables/servers';
import { listsOf, showsInventory } from '../../composables/serverTabs';
import { formatNumber, formatPlayed, formatLocale, t, type TextKey } from '../../i18n';
import ProgressBar from '../ProgressBar.vue';
import Switch from '../Switch.vue';
import StatIcons from './StatIcons.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

const props = defineProps<{
  player: KnownPlayer;
  kind?: string;
  state: PlayerState | null;
  loaded: boolean;
  failure: string;
  disabled: boolean;
  /** The server is starting. */
  blocked: boolean;
}>();
const emit = defineEmits<{ retry: []; setList: [list: PlayerList, on: boolean] }>();

const DIMENSIONS: Record<string, TextKey> = {
  'minecraft:overworld': 'players.overworld',
  'minecraft:the_nether': 'players.nether',
  'minecraft:the_end': 'players.end',
};
const dimension = computed(() => {
  const id = props.state?.dimension;
  if (!id) return '';
  const key = DIMENSIONS[id];
  return key ? t(key) : id;
});
const coordinates = computed(() => props.state?.position?.map(Math.floor).join(' ') ?? '');

const deeds = computed(() => {
  const done = props.state?.deeds;
  if (!done) return [];
  const count = (value: number) => formatNumber(value);
  const far =
    done.metres < 1000
      ? `${done.metres} m`
      : `${(done.metres / 1000).toLocaleString(formatLocale.value, { maximumFractionDigits: 1 })} km`;
  return [
    ['players.playedLabel', formatPlayed(done.playedMinutes)],
    ['players.deaths', count(done.deaths)],
    ['players.playerKills', count(done.playerKills)],
    ['players.mobKills', count(done.mobKills)],
    ['players.blocksMined', count(done.blocksMined)],
    ['players.itemsCrafted', count(done.itemsCrafted)],
    ['players.distance', far],
    ['players.jumps', count(done.jumps)],
    ['players.joined', count(done.joined)],
  ] as const;
});
</script>

<template>
  <div class="flex flex-col gap-4">
    <section class="panel">
      <div class="grid grid-cols-2 gap-x-8 gap-y-3">
        <Switch :model-value="player.op" :label="t('players.opSwitch')" :disabled="disabled" @update:model-value="emit('setList', 'ops', $event)" />
        <Switch v-if="listsOf(kind).includes('whitelist')" :model-value="player.whitelisted" :label="t('players.allowSwitch')" :disabled="disabled" @update:model-value="emit('setList', 'whitelist', $event)" />
      </div>
      <p v-if="blocked" class="field-hint">{{ t('players.blocked') }}</p>
    </section>

    <template v-if="!showsInventory(kind)" />
    <p v-else-if="!loaded" class="m-0 text-secondary" aria-live="polite">{{ t('common.loading') }}</p>
    <div v-else-if="failure && !state" class="panel">
      <p class="m-0 mb-3 text-red" role="alert">{{ failure }}</p>
      <Button @click="emit('retry')">{{ t('common.retry') }}</Button>
    </div>
    <p v-else-if="!state" class="panel m-0 text-secondary">{{ t('players.neverSeen') }}</p>
    <template v-else>
      <p v-if="failure" class="m-0 text-sm text-red" role="alert">{{ failure }}</p>
      <section class="panel flex flex-col gap-3">
        <div class="flex flex-wrap items-center gap-x-6 gap-y-2">
          <StatIcons kind="health" :value="state.health" :label="t('players.health')" />
          <StatIcons kind="food" :value="state.food" :label="t('players.food')" />
        </div>
        <div>
          <p class="m-0 mb-1.5 font-semibold text-contrast">{{ t('players.level', { level: state.level }) }}</p>
          <ProgressBar :percent="Math.round(state.levelProgress * 100)" :label="t('players.level', { level: state.level })" />
        </div>
        <dl v-if="dimension || coordinates" class="m-0 flex flex-wrap items-center gap-x-8 gap-y-2">
          <div v-if="dimension">
            <dt class="text-sm text-secondary">{{ t('players.dimension') }}</dt>
            <dd class="m-0 text-contrast">{{ dimension }}</dd>
          </div>
          <div v-if="coordinates">
            <dt class="text-sm text-secondary">{{ t('players.position') }}</dt>
            <dd class="m-0 flex items-center gap-2 text-contrast">
              <span class="select-all font-mono">{{ coordinates }}</span>
              <Button
                icon-only size="xs"
                :aria-label="`${t('common.copy')}: ${coordinates}`"
                :title="t('common.copy')"
                @click="copyText(coordinates)"
              >
                <CopyIcon aria-hidden="true" />
              </Button>
            </dd>
          </div>
        </dl>
      </section>
      <dl v-if="deeds.length" class="m-0 grid grid-cols-3 gap-2">
        <div v-for="[key, value] in deeds" :key="key" class="rounded-xl border border-solid border-surface-5 bg-surface-2 px-3 py-2">
          <dt class="text-sm text-secondary">{{ t(key) }}</dt>
          <dd class="m-0 text-lg font-bold text-contrast">{{ value }}</dd>
        </div>
      </dl>
    </template>
  </div>
</template>
