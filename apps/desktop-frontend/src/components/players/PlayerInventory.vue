<script setup lang="ts">
import { PackageClosedIcon, RefreshCwIcon, TrashIcon } from '@orbiont/assets';
import { computed, ref, shallowRef, watch } from 'vue';

import type { EquipmentPlace, Item, ItemPlace, PlayerState } from '../../api';
import { useItems } from '../../composables/items';
import { confirm } from '../../composables/feedback';
import { formatDate, locale, rtl, t, type TextKey } from '../../i18n';
import ContextMenu, { type ContextItem } from '../ContextMenu.vue';
import ModalWindow from '../ModalWindow.vue';
import ProgressBar from '../ProgressBar.vue';
import ItemSlot from './ItemSlot.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

const props = defineProps<{
  serverId: number;
  state: PlayerState | null;
  loaded: boolean;
  reading: boolean;
  failure: string;
  connected: boolean;
}>();
const emit = defineEmits<{ refresh: []; remove: [place: ItemPlace, slot: number, item: string] }>();
const items = useItems(() => props.serverId);

const WORN: EquipmentPlace[] = ['head', 'chest', 'legs', 'feet'];
const placeName = (place: EquipmentPlace) => t(`players.place.${place}` as TextKey);
const at = (list: Item[] | undefined, slot: number) => list?.find((item) => item.slot === slot) ?? null;
const range = (from: number, length: number) => Array.from({ length }, (_, index) => from + index);

const saved = computed(() =>
  props.state?.savedAt ? t('players.savedAt', { date: formatDate(new Date(props.state.savedAt).toISOString(), true) }) : '',
);

watch(
  [() => props.state, locale],
  () => {
    const ids: string[] = [];
    const enchantments: string[] = [];
    const collect = (item: Item | null) => {
      if (!item) return;
      ids.push(item.id);
      enchantments.push(...(item.enchantments ?? []).map((one) => one.id));
      item.contents?.forEach(collect);
    };
    const now = props.state;
    if (!now) return;
    [...now.inventory, ...now.enderChest, ...Object.values(now.equipment)].forEach(collect);
    items.need(ids, enchantments);
  },
  { immediate: true },
);

/** The boxes opened one inside another; the last one is shown. */
const boxes = ref<Item[]>([]);
const box = computed(() => boxes.value.at(-1));
const boxSlots = computed(() => {
  const inside = box.value?.contents ?? [];
  const last = Math.max(-1, ...inside.map((item) => item.slot));
  return range(0, box.value?.id.endsWith('bundle') ? last + 1 : Math.max(27, last + 1));
});

const menuAt = ref<{ x: number; y: number } | null>(null);
const menu = shallowRef<ContextItem[]>([]);
let from: HTMLElement | null = null;

function openMenu(button: HTMLElement, item: Item, place: ItemPlace, slot: number) {
  const actions: ContextItem[] = [];
  if (item.contents?.length) {
    actions.push({ label: t('players.seeContents'), icon: PackageClosedIcon, action: () => (boxes.value = [item]) });
  }
  if (props.connected) {
    actions.push({ label: t('players.takeAway'), icon: TrashIcon, danger: true, action: () => void take(item, place, slot) });
  }
  if (!actions.length) return;
  from = button;
  menu.value = actions;
  const rect = button.getBoundingClientRect();
  menuAt.value = { x: rtl.value ? rect.right : rect.left, y: rect.bottom + 4 };
}

function closeMenu(dismissed: boolean) {
  menuAt.value = null;
  if (!dismissed) from?.focus();
}

async function take(item: Item, place: ItemPlace, slot: number) {
  const { confirmed } = await confirm({
    title: t('players.takeTitle', { item: item.name ?? items.name(item.id) }),
    text: t('players.takeText'),
    confirmLabel: t('players.takeAway'),
    danger: true,
  });
  if (confirmed) emit('remove', place, slot, item.id);
}
</script>

<template>
  <div class="flex flex-col gap-4">
    <div class="flex flex-wrap items-center gap-3">
      <p class="m-0 min-w-0 flex-1 text-sm text-secondary">
        {{ saved }}
        <span v-if="state && !connected" class="block">{{ t('players.readOnly') }}</span>
      </p>
      <Button :loading="reading" @click="emit('refresh')">
        <RefreshCwIcon aria-hidden="true" /> {{ t('players.refresh') }}
      </Button>
    </div>

    <div v-if="items.progress.value" class="flex flex-col gap-1.5" aria-live="polite">
      <span class="text-sm text-secondary">{{ items.progress.value.text }}</span>
      <ProgressBar :percent="items.progress.value.percent" :label="items.progress.value.text" />
    </div>
    <p v-else-if="items.error.value" class="m-0 text-sm text-secondary" role="alert">
      {{ t('players.iconsFailed') }} {{ items.error.value }}
      <button type="button" class="link-button" @click="items.retry()">{{ t('common.retry') }}</button>
    </p>

    <p v-if="failure" class="m-0 text-sm text-red" role="alert">{{ failure }}</p>
    <p v-if="!loaded" class="m-0 text-secondary" aria-live="polite">{{ t('common.loading') }}</p>
    <p v-else-if="!state && !failure" class="panel m-0 text-secondary">{{ t('players.neverSeen') }}</p>
    <template v-else-if="state">
      <section>
        <h3 class="title">{{ t('players.equipment') }}</h3>
        <div dir="ltr" class="slots">
          <ItemSlot
            v-for="place in WORN"
            :key="place"
            :server-id="serverId"
            :item="state.equipment[place]"
            :place="placeName(place)"
            @open="openMenu($event, state!.equipment[place]!, place, 0)"
          />
          <ItemSlot
            class="col-start-6"
            :server-id="serverId"
            :item="state.equipment.offhand"
            :place="placeName('offhand')"
            @open="openMenu($event, state!.equipment.offhand!, 'offhand', 0)"
          />
        </div>
      </section>
      <section>
        <h3 class="title">{{ t('players.inventory') }}</h3>
        <div dir="ltr" class="slots">
          <ItemSlot
            v-for="slot in range(9, 27)"
            :key="slot"
            :server-id="serverId"
            :item="at(state.inventory, slot)"
            @open="openMenu($event, at(state!.inventory, slot)!, 'inventory', slot)"
          />
        </div>
        <div dir="ltr" class="slots mt-3">
          <ItemSlot
            v-for="slot in range(0, 9)"
            :key="slot"
            :server-id="serverId"
            :item="at(state.inventory, slot)"
            :selected="slot === state.selectedSlot"
            @open="openMenu($event, at(state!.inventory, slot)!, 'inventory', slot)"
          />
        </div>
      </section>
      <section>
        <h3 class="title">{{ t('players.enderChest') }}</h3>
        <div dir="ltr" class="slots">
          <ItemSlot
            v-for="slot in range(0, 27)"
            :key="slot"
            :server-id="serverId"
            :item="at(state.enderChest, slot)"
            @open="openMenu($event, at(state!.enderChest, slot)!, 'ender', slot)"
          />
        </div>
      </section>
    </template>

    <ContextMenu :at="menuAt" :groups="[menu]" :label="t('players.inventory')" @close="closeMenu" />

    <ModalWindow v-if="box" :title="box.name ?? items.name(box.id)" @close="boxes = []">
      <div class="overflow-y-auto p-6">
        <div dir="ltr" class="slots">
          <ItemSlot
            v-for="slot in boxSlots"
            :key="`${boxes.length}-${slot}`"
            :server-id="serverId"
            :item="at(box.contents, slot)"
            @open="at(box!.contents, slot)?.contents?.length && boxes.push(at(box!.contents, slot)!)"
          />
        </div>
        <Button v-if="boxes.length > 1" class="mt-4" @click="boxes.pop()">{{ t('players.back') }}</Button>
      </div>
    </ModalWindow>
  </div>
</template>

<style scoped>
.slots {
  display: grid;
  grid-template-columns: repeat(9, minmax(0, 3rem));
  gap: 0.25rem;
}
.title {
  margin: 0 0 0.5rem;
  color: var(--color-text-primary);
  font-size: 1rem;
  font-weight: 590;
}
</style>
