<script setup lang="ts">
import { computed, ref, useId } from 'vue';

import type { Item } from '../../api';
import { useItems } from '../../composables/items';
import { usePopup } from '../../composables/popup';
import { t } from '../../i18n';

/** One square of an inventory, with what is in it told on hover and focus. */
const props = defineProps<{ serverId: number; item: Item | null; place?: string; selected?: boolean }>();
const emit = defineEmits<{ open: [button: HTMLElement] }>();
const items = useItems(() => props.serverId);
const id = useId();

const button = ref<HTMLElement | null>(null);
const panel = ref<HTMLElement | null>(null);
const { open, style } = usePopup(button, panel, { maxHeight: 400, gap: 6 });

const icon = computed(() => (props.item ? items.icon(props.item.id) : undefined));
const name = computed(() => (props.item ? items.name(props.item.id) : ''));
const letters = computed(() => name.value.slice(0, 3));
const enchanted = computed(() => Boolean(props.item?.enchantments?.length));
const worn = computed(() => {
  const { damage, maxDamage } = props.item ?? {};
  return damage && maxDamage ? Math.max(0, (maxDamage - damage) / maxDamage) : null;
});

const SHOWN = 8;
const inside = computed(() => props.item?.contents ?? []);
const label = computed(() => {
  if (!props.item) return '';
  const own = props.item.name ? `${props.item.name} (${name.value})` : name.value;
  return [props.place, own, props.item.count > 1 ? `× ${props.item.count}` : ''].filter(Boolean).join(' ');
});

function roman(value: number): string {
  if (value < 1 || value > 3999) return String(value);
  const marks: [number, string][] = [
    [1000, 'M'], [900, 'CM'], [500, 'D'], [400, 'CD'], [100, 'C'], [90, 'XC'],
    [50, 'L'], [40, 'XL'], [10, 'X'], [9, 'IX'], [5, 'V'], [4, 'IV'], [1, 'I'],
  ];
  let rest = value;
  let text = '';
  for (const [size, mark] of marks) {
    while (rest >= size) {
      text += mark;
      rest -= size;
    }
  }
  return text;
}

function onFocus(event: FocusEvent) {
  // A click also focuses it: only the keyboard asks to see.
  if ((event.target as HTMLElement).matches(':focus-visible') && 'keyboard' in document.documentElement.dataset) {
    open.value = true;
  }
}
function onClick() {
  open.value = false;
  if (button.value) emit('open', button.value);
}
</script>

<template>
  <button
    v-if="item"
    ref="button"
    type="button"
    class="slot"
    :class="{ 'is-enchanted': enchanted, 'is-selected': selected }"
    :aria-label="label"
    :aria-describedby="open ? id : undefined"
    @click="onClick"
    @pointerenter="open = true"
    @pointerleave="open = false"
    @focus="onFocus"
    @blur="open = false"
  >
    <img v-if="icon" :src="icon" alt="" class="icon" />
    <span v-else class="letters" aria-hidden="true">{{ letters }}</span>
    <span v-if="item.count > 1" class="count" aria-hidden="true">{{ item.count }}</span>
    <span v-if="worn !== null" class="wear" aria-hidden="true">
      <span :class="worn > 0.5 ? 'bg-green' : worn > 0.2 ? 'bg-orange' : 'bg-red'" :style="{ width: `${worn * 100}%` }" />
    </span>
    <Teleport to="body">
      <div
        v-if="open"
        :id="id"
        ref="panel"
        role="tooltip"
        class="pointer-events-none fixed z-50 max-w-xs overflow-hidden rounded-xl border border-solid border-surface-5 bg-surface-4 px-3 py-2 text-start text-sm text-primary shadow-2xl"
        :style="style"
      >
        <span v-if="item.name" class="block break-words text-base italic text-contrast" dir="auto">{{ item.name }}</span>
        <span class="block font-semibold capitalize text-contrast">{{ name }}</span>
        <span v-for="one in item.enchantments" :key="one.id" class="block text-purple">
          {{ items.enchantment(one.id) }} {{ roman(one.level) }}
        </span>
        <span v-if="item.maxDamage" class="block">
          {{ t('players.durability', { left: item.maxDamage - (item.damage ?? 0), total: item.maxDamage }) }}
        </span>
        <span v-for="one in inside.slice(0, SHOWN)" :key="one.slot" class="block">{{ one.count }} × {{ one.name ?? items.name(one.id) }}</span>
        <span v-if="inside.length > SHOWN" class="block">…</span>
        <span class="mt-1 block break-all font-mono text-secondary">{{ item.id }}</span>
      </div>
    </Teleport>
  </button>
  <div v-else class="slot" :class="{ 'is-selected': selected }" :title="place" />
</template>

<style scoped>
.slot {
  position: relative;
  display: flex;
  width: 100%;
  min-width: 0;
  aspect-ratio: 1;
  align-items: center;
  justify-content: center;
  border: 1px solid var(--surface-5);
  border-radius: 0.5rem;
  background: var(--surface-3);
  padding: 0;
  color: var(--color-text-primary);
  font: inherit;
}
button.slot {
  cursor: pointer;
}
button.slot:hover {
  background: var(--surface-4);
}
.is-enchanted {
  border-color: var(--color-purple);
  box-shadow: inset 0 0 0.4rem var(--color-purple);
}
.is-selected {
  border: 2px solid var(--color-text-primary);
}
.icon {
  width: 75%;
  height: 75%;
  object-fit: contain;
  image-rendering: pixelated;
}
.letters {
  font-size: 0.875rem;
  font-weight: 590;
  text-transform: capitalize;
}
.count {
  position: absolute;
  right: 0.2rem;
  bottom: 0;
  font-size: 0.875rem;
  font-weight: 650;
  text-shadow: 0 0 3px var(--surface-1), 0 0 3px var(--surface-1);
}
.wear {
  position: absolute;
  right: 12%;
  bottom: 0.2rem;
  left: 12%;
  height: 3px;
  overflow: hidden;
  border-radius: 999px;
  background: var(--surface-5);
}
.wear > span {
  display: block;
  height: 100%;
}
</style>
