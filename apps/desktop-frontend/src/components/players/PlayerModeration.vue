<script setup lang="ts">
import { computed, ref } from 'vue';

import type { KnownPlayer } from '../../api';
import { confirm } from '../../composables/feedback';
import { banLabel, usePlayerActions } from '../../composables/players';
import { useServer } from '../../composables/servers';
import { cannot, listsOf } from '../../composables/serverTabs';
import { t } from '../../i18n';
import Select from '../Select.vue';
import BanWindow from './BanWindow.vue';
import GiveWindow from './GiveWindow.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

const props = defineProps<{ serverId: number; player: KnownPlayer; connected: boolean; bedrock: boolean }>();
const emit = defineEmits<{ changed: [] }>();
const { record, state } = useServer(() => props.serverId);
const { working, blocked, setList, act, message, kick, mode } = usePlayerActions(
  () => props.serverId,
  () => emit('changed'),
);

const kind = computed(() => record.value?.kind);
const hasBans = computed(() => listsOf(kind.value).includes('bannedPlayers'));
const off = computed(() => !props.connected || working.value);
const modes = computed(() => [
  { value: '', label: t('players.gameMode') },
  ...(['survival', 'creative', 'adventure', 'spectator'] as const).map((value) => ({
    value,
    label: t(`value.${value}`),
  })),
]);

const target = ref('');
const others = computed(() => (state.value?.players ?? []).filter((name) => name !== props.player.name));
const targets = computed(() => [
  { value: '', label: t(others.value.length ? 'players.choosePlayer' : 'players.nobodyElse') },
  ...others.value.map((name) => ({ value: name, label: name })),
]);
async function teleport() {
  const to = target.value;
  if (others.value.includes(to)) await act('teleport', props.player.name, to);
}

const levels = ref('');
const validLevels = computed(() => {
  const value = levels.value.trim();
  return /^[+-]?\d{1,5}$/.test(value) && Number(value) !== 0 && Math.abs(Number(value)) <= 10_000;
});
async function giveLevels() {
  if (off.value || !validLevels.value) return;
  if (await act('levels', props.player.name, String(Number(levels.value)))) levels.value = '';
}

const banning = ref(false);
const giving = ref(false);

async function destroy(action: 'clear' | 'kill') {
  const name = props.player.name;
  const { confirmed } = await confirm({
    title: t(`players.${action}Title`, { name }),
    text: t(`players.${action}Text`),
    confirmLabel: t(`players.${action}`),
    danger: true,
  });
  if (confirmed) await act(action, name);
}

async function banIp() {
  const name = props.player.name;
  const { confirmed, text } = await confirm({
    title: t('players.banIpTitle', { name }),
    text: t('players.banIpText'),
    confirmLabel: t('players.banIp'),
    danger: true,
    input: { label: t('players.reason'), value: '', optional: true },
  });
  if (confirmed) await act('banIp', name, text.trim());
}
</script>

<template>
  <div class="flex flex-col gap-4">
    <p v-if="blocked" class="m-0 text-sm text-secondary">{{ t('players.blocked') }}</p>
    <p v-else-if="!connected" class="m-0 text-sm text-secondary">{{ t('players.needsOnline') }}</p>

    <section v-if="!cannot(kind, 'talk')" class="panel">
      <h3 class="panel-title mb-3">{{ t('players.communication') }}</h3>
      <Button :disabled="off" @click="message(player.name)">{{ t('players.message') }}</Button>
    </section>

    <section class="panel flex flex-col gap-3">
      <h3 class="panel-title">{{ t('players.gameplay') }}</h3>
      <Select
        v-if="!cannot(kind, 'mode')"
        class="w-64"
        model-value=""
        :options="modes"
        :disabled="off"
        :aria-label="t('players.gameMode')"
        @update:model-value="mode(player.name, $event)"
      />
      <div v-if="!cannot(kind, 'teleport')" class="flex flex-wrap items-center gap-2">
        <Select v-model="target" class="w-64" :options="targets" :disabled="off || !others.length" :aria-label="t('players.teleportTo')" />
        <Button :disabled="off || !others.includes(target)" @click="teleport">{{ t('players.teleport') }}</Button>
      </div>
      <form v-if="!cannot(kind, 'levels')" class="flex flex-wrap items-center gap-2" @submit.prevent="giveLevels">
        <Input
          v-model="levels"
          wrapper-class="w-64"
          inputmode="numeric"
          autocomplete="off"
          :disabled="!connected"
          :aria-label="t('players.levels')"
          :placeholder="t('players.levelsHint')"
        />
        <Button native-type="submit" :disabled="off || !validLevels">{{ t('players.levels') }}</Button>
      </form>
      <div class="flex flex-wrap gap-2">
        <Button :disabled="off" @click="act('heal', player.name)">{{ t('players.heal') }}</Button>
        <Button :disabled="off" @click="act('feed', player.name)">{{ t('players.feed') }}</Button>
        <Button :disabled="off" @click="giving = true">{{ t('players.give') }}</Button>
      </div>
    </section>

    <section class="panel">
      <h3 class="panel-title mb-3">{{ t('players.danger') }}</h3>
      <p v-if="player.banned" class="m-0 mb-3">
        <span class="block font-semibold text-red">{{ banLabel(player) }}</span>
        <span v-if="player.banReason" class="block break-words text-sm text-secondary" dir="auto">{{ player.banReason }}</span>
      </p>
      <div class="flex flex-wrap gap-2">
        <Button v-if="!cannot(kind, 'kick')" type="outlined" color="red" :disabled="off" @click="kick(player.name)">{{ t('players.kick') }}</Button>
        <template v-if="hasBans">
          <Button v-if="player.banned" :disabled="working || blocked" @click="setList(player.name, 'bannedPlayers', false)">
            {{ t('players.unban') }}
          </Button>
          <Button v-else type="outlined" color="red" :disabled="working || blocked" @click="banning = true">
            {{ t('players.ban') }}
          </Button>
          <Button v-if="!bedrock" type="outlined" color="red" :disabled="off" @click="banIp">{{ t('players.banIp') }}</Button>
        </template>
        <Button v-if="!cannot(kind, 'clear')" type="outlined" color="red" :disabled="off" @click="destroy('clear')">{{ t('players.clear') }}</Button>
        <Button type="outlined" color="red" :disabled="off" @click="destroy('kill')">{{ t('players.kill') }}</Button>
      </div>
    </section>

    <BanWindow v-if="banning" :server-id="serverId" :name="player.name" @close="banning = false" @changed="emit('changed')" />
    <GiveWindow
      v-if="giving"
      :server-id="serverId"
      :name="player.name"
      :connected="connected"
      :bedrock="bedrock"
      @close="giving = false"
      @changed="emit('changed')"
    />
  </div>
</template>
