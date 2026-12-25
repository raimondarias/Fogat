<script setup lang="ts">
import { PlusIcon, TrashIcon } from '@orbiont/assets';
import { open } from '@tauri-apps/plugin-dialog';
import { computed, onMounted, ref, watch } from 'vue';

import * as api from '../../api';
import type { Addon } from '../../api';
import StopFirst from '../../components/StopFirst.vue';
import Toggle from '../../components/Toggle.vue';
import { confirm } from '../../composables/feedback';
import { refreshStates, run, useServer } from '../../composables/servers';
import { runTask, withBackup } from '../../composables/tasks';
import { t, tn } from '../../i18n';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

/** Add-ons of Mojang's Bedrock server, for the world in use. */
const props = defineProps<{ serverId: number }>();
const { state } = useServer(() => props.serverId);

const addons = ref<Addon[]>([]);
const loading = ref(true);
const working = ref(false);
const locked = computed(() => Boolean(state.value?.running || state.value?.busy) || working.value);

async function load() {
  await run(async () => (addons.value = await api.listAddons(props.serverId)));
  loading.value = false;
}
watch(() => props.serverId, load);
onMounted(load);

async function change(title: string, done: () => string, action: () => Promise<unknown>) {
  working.value = true;
  await runTask({ serverId: props.serverId, title, done }, action);
  working.value = false;
  void refreshStates();
  await load();
}

async function add() {
  const picked = await open({
    multiple: true,
    title: t('addons.add'),
    filters: [{ name: '.mcaddon, .mcpack', extensions: ['mcaddon', 'mcpack', 'zip'] }],
  });
  const paths = typeof picked === 'string' ? [picked] : (picked ?? []);
  if (!paths.length) return;
  let count = 0;
  await change(
    t('addons.add'),
    () => tn('addons.added', count),
    async () => (count = await api.addAddons(props.serverId, paths)),
  );
}

async function toggle(addon: Addon, on: boolean) {
  working.value = true;
  await run(() => api.setAddonActive(props.serverId, addon.id, on));
  working.value = false;
  await load();
}

async function remove(addon: Addon) {
  const { confirmed } = await confirm({
    title: t('content.removeTitle', { name: addon.name }),
    text: withBackup(t('addons.removeText')),
    confirmLabel: t('content.remove'),
    danger: true,
  });
  if (!confirmed) return;
  await change(addon.name, () => t('content.removed', { name: addon.name }), () =>
    api.removeAddon(props.serverId, addon.id),
  );
}
</script>

<template>
  <StopFirst v-if="state?.running" :server-id="serverId" :text="t('content.stopFirst')" class="mb-5" />
  <div class="flex flex-wrap items-center gap-2">
    <p class="m-0 min-w-64 flex-1 leading-relaxed text-secondary">{{ t('addons.text') }}</p>
    <Button type="colored" :loading="working" :disabled="locked" @click="add">
      <PlusIcon aria-hidden="true" /> {{ t('addons.add') }}
    </Button>
  </div>
  <p v-if="loading" class="text-secondary">{{ t('common.loading') }}</p>
  <div v-else-if="!addons.length" class="panel mt-4">
    <h3 class="panel-title">{{ t('addons.emptyTitle') }}</h3>
    <p class="m-0 mt-1 text-secondary">{{ t('addons.emptyText') }}</p>
  </div>
  <ul v-else class="panel m-0 mt-4 list-none !py-2">
    <li v-for="addon in addons" :key="addon.id" class="row">
      <Toggle
        :model-value="addon.active"
        :label="t('content.enable', { name: addon.name })"
        :disabled="locked"
        @update:model-value="toggle(addon, $event)"
      />
      <span class="min-w-48 flex-1">
        <span class="block break-words font-semibold" :class="addon.active ? 'text-contrast' : 'text-secondary'">
          {{ addon.name }}
        </span>
        <span class="block text-sm text-secondary">
          {{ t(addon.kind === 'behavior' ? 'addons.behavior' : 'addons.resource') }} · {{ addon.version }}
        </span>
      </span>
      <button
        type="button"
        class="icon-button disabled:opacity-50"
        :disabled="locked"
        :aria-label="`${t('content.remove')}: ${addon.name}`"
        :title="t('content.remove')"
        @click="remove(addon)"
      >
        <TrashIcon class="size-icon-sm" aria-hidden="true" />
      </button>
    </li>
  </ul>
</template>
