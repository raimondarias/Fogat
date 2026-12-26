<script setup lang="ts">
import { ref, watch } from 'vue';

import * as api from '../api';
import { confirm } from '../composables/feedback';
import { run } from '../composables/servers';
import { t, tBackend, type TextKey } from '../i18n';
import Switch from './Switch.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

/** Notices of one server in a Discord channel. */
const props = defineProps<{ serverId: number }>();

const EVENTS: { id: keyof api.DiscordEvents; label: TextKey }[] = [
  { id: 'started', label: 'discordNotices.started' },
  { id: 'stopped', label: 'discordNotices.stopped' },
  { id: 'crashed', label: 'discordNotices.crashed' },
  { id: 'joined', label: 'discordNotices.joined' },
  { id: 'left', label: 'discordNotices.left' },
];

const status = ref<api.DiscordStatus>();
const address = ref('');
const working = ref<'save' | 'test' | 'remove'>();

async function load() {
  const id = props.serverId;
  await run(async () => {
    const found = await api.discordState(id);
    if (id === props.serverId) status.value = found;
  });
}

watch(
  () => props.serverId,
  () => {
    status.value = undefined;
    address.value = '';
    void load();
  },
  { immediate: true },
);

async function act(name: 'save' | 'test' | 'remove', action: () => Promise<unknown>, done: TextKey) {
  working.value = name;
  const worked = await run(action, t(done));
  await load();
  working.value = undefined;
  return worked;
}

async function connect() {
  const value = address.value.trim();
  if (!value) return;
  if (await act('save', () => api.discordSetAddress(props.serverId, value), 'discordNotices.saved')) address.value = '';
}

const test = () => act('test', () => api.discordTest(props.serverId), 'discordNotices.tested');

async function remove() {
  const { confirmed } = await confirm({
    title: t('discordNotices.removeTitle'),
    text: t('discordNotices.removeText'),
    confirmLabel: t('discordNotices.remove'),
    danger: true,
  });
  if (confirmed) await act('remove', () => api.discordRemoveAddress(props.serverId), 'discordNotices.removed');
}

async function toggle(id: keyof api.DiscordEvents, value: boolean) {
  if (!status.value) return;
  status.value.events = { ...status.value.events, [id]: value };
  if (!(await run(() => api.discordSave(props.serverId, status.value!.events)))) await load();
}
</script>

<template>
  <section v-if="status" class="panel mt-4">
    <h2 class="panel-title">Discord</h2>
    <p class="m-0 mt-1 text-secondary">{{ t('discordNotices.text') }}</p>

    <p v-if="status.error" class="field-error" role="alert">{{ tBackend(status.error) }}</p>

    <form class="mt-4" novalidate @submit.prevent="connect">
      <label for="discord-address" class="block font-semibold text-contrast">{{ t('discordNotices.address') }}</label>
      <p class="m-0 mt-0.5 text-sm text-secondary">
        {{ t(status.connected ? 'discordNotices.connected' : 'discordNotices.where') }}
      </p>
      <div class="mt-2 flex flex-wrap items-center gap-3">
        <Input
          id="discord-address"
          v-model="address"
          type="password"
          wrapper-class="min-w-64 max-w-md flex-1"
          autocomplete="off"
          :spellcheck="false"
        />
        <Button native-type="submit" :loading="working === 'save'" :disabled="!address.trim() || Boolean(working)">
          {{ t('common.save') }}
        </Button>
      </div>
    </form>

    <template v-if="status.connected">
      <div class="mt-3 flex flex-wrap gap-2">
        <Button :loading="working === 'test'" :disabled="Boolean(working)" @click="test">{{ t('discordNotices.test') }}</Button>
        <Button type="outlined" color="red" :disabled="Boolean(working)" @click="remove">{{ t('discordNotices.remove') }}</Button>
      </div>
      <ul class="m-0 mt-4 list-none p-0">
        <li v-for="event in EVENTS" :key="event.id" class="border-0 border-t border-solid border-surface-5 py-3">
          <Switch :model-value="status.events[event.id]" :label="t(event.label)" @update:model-value="toggle(event.id, $event)" />
        </li>
      </ul>
    </template>
  </section>
</template>
