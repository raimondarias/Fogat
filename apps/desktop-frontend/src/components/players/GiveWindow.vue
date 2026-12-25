<script setup lang="ts">
import { SearchIcon } from '@orbiont/assets';
import { computed, onMounted, ref, useId, watch } from 'vue';

import { useItems } from '../../composables/items';
import { usePlayerActions } from '../../composables/players';
import { locale, t } from '../../i18n';
import ModalWindow from '../ModalWindow.vue';
import PageButtons from '../PageButtons.vue';
import ProgressBar from '../ProgressBar.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

const props = defineProps<{ serverId: number; name: string; connected: boolean; bedrock: boolean }>();
const emit = defineEmits<{ close: []; changed: [] }>();
const { working, act } = usePlayerActions(
  () => props.serverId,
  () => emit('changed'),
);
const items = useItems(() => props.serverId);
const id = useId();

const PER_PAGE = 48;
const query = ref('');
const page = ref(1);
/** Bedrock has no list to choose from: its id is written. */
const chosen = ref('');
const count = ref('1');

const plain = (text: string) => text.normalize('NFD').replace(/\p{Diacritic}/gu, '').toLowerCase();
const found = computed(() => {
  const text = plain(query.value.trim());
  return (items.list.value ?? []).filter((item) => plain(item.name).includes(text) || item.id.includes(text));
});
const pages = computed(() => Math.max(1, Math.ceil(found.value.length / PER_PAGE)));
const shown = computed(() => found.value.slice((page.value - 1) * PER_PAGE, page.value * PER_PAGE));
watch(query, () => (page.value = 1));
// Only the pictures of what is in sight.
watch(shown, (list) => {
  if (list.length) items.need(list.map((item) => item.id));
});

const fullId = computed(() => {
  const value = chosen.value.trim();
  if (!/^[a-z0-9_:./-]+$/.test(value)) return '';
  return value.includes(':') ? value : `minecraft:${value}`;
});
const validCount = computed(() => {
  const value = count.value.trim();
  return /^\d{1,4}$/.test(value) && Number(value) >= 1 && Number(value) <= 6400;
});
const ready = computed(() => props.connected && Boolean(fullId.value) && validCount.value && !working.value);

async function give() {
  if (!ready.value) return;
  await act('give', props.name, `${fullId.value} ${Number(count.value)}`);
}

function load() {
  if (!props.bedrock) items.needList();
}
function retry() {
  load();
  items.retry();
}
watch(locale, load);
onMounted(load);
</script>

<template>
  <ModalWindow :title="t('players.giveTitle', { name })" @close="emit('close')">
    <div class="min-h-0 overflow-y-auto p-6">
      <div v-if="bedrock">
        <label :for="`${id}-item`" class="field-label">{{ t('players.itemId') }}</label>
        <Input :id="`${id}-item`" v-model="chosen" wrapper-class="w-full" placeholder="minecraft:stone" autocomplete="off" :spellcheck="false" />
      </div>
      <template v-else>
        <Input
          v-model="query"
          type="search" clearable :clear-label="t('common.clear')"
          :icon="SearchIcon"
          wrapper-class="w-full"
          :aria-label="t('players.searchItems')"
          :placeholder="t('players.searchItems')"
        />
        <div v-if="items.progress.value" class="mt-3 flex flex-col gap-1.5" aria-live="polite">
          <span class="text-sm text-secondary">{{ items.progress.value.text }}</span>
          <ProgressBar :percent="items.progress.value.percent" :label="items.progress.value.text" />
        </div>
        <p v-if="items.error.value" class="text-sm text-secondary" role="alert">
          {{ items.error.value }}
          <button type="button" class="link-button" @click="retry">{{ t('common.retry') }}</button>
        </p>
        <p v-else-if="!items.list.value" class="text-secondary" aria-live="polite">{{ t('common.loading') }}</p>
        <p v-else-if="!found.length" class="text-secondary" aria-live="polite">{{ t('players.noItems') }}</p>
        <div v-if="shown.length" class="mt-3 grid grid-cols-8 gap-1">
          <button
            v-for="item in shown"
            :key="item.id"
            type="button"
            class="item"
            :aria-pressed="chosen === item.id"
            :aria-label="item.name"
            :title="item.name"
            @click="chosen = item.id"
          >
            <img v-if="items.icon(item.id)" :src="items.icon(item.id)" alt="" />
            <span v-else aria-hidden="true">{{ item.name.slice(0, 3) }}</span>
          </button>
        </div>
        <PageButtons v-model="page" class="mt-3 justify-center" :count="pages" :label="t('players.give')" />
      </template>
    </div>
    <form class="flex flex-wrap items-center gap-3 border-0 border-t border-solid border-surface-5 px-6 py-4" @submit.prevent="give">
      <span class="min-w-0 flex-1 truncate font-semibold text-contrast" aria-live="polite">
        {{ bedrock ? '' : chosen ? items.list.value?.find((item) => item.id === chosen)?.name : t('players.chooseItem') }}
      </span>
      <label :for="`${id}-count`" class="text-secondary">{{ t('players.amount') }}</label>
      <Input :id="`${id}-count`" v-model="count" wrapper-class="w-24" inputmode="numeric" autocomplete="off" :error="!validCount" />
      <Button native-type="submit" :loading="working" :disabled="!ready">{{ t('players.giveNow') }}</Button>
    </form>
  </ModalWindow>
</template>

<style scoped>
.item {
  display: flex;
  aspect-ratio: 1;
  min-width: 0;
  align-items: center;
  justify-content: center;
  border: 1px solid var(--surface-5);
  border-radius: 0.5rem;
  background: var(--surface-3);
  padding: 0;
  color: var(--color-text-primary);
  font: inherit;
  font-size: 0.875rem;
  cursor: pointer;
}
.item:hover {
  background: var(--surface-4);
}
.item[aria-pressed='true'] {
  border-color: var(--color-brand);
  background: var(--color-brand-highlight);
}
.item img {
  width: 70%;
  height: 70%;
  object-fit: contain;
  image-rendering: pixelated;
}
</style>
