<script setup lang="ts">
import { computed } from 'vue';

import type { Item } from '../link';

/** One square of an inventory. */
const props = defineProps<{ item: Item | null; name: string; icon?: string; place?: string }>();
defineEmits<{ open: [] }>();

const left = computed(() => {
  const { damage, maxDamage } = props.item ?? {};
  return damage && maxDamage ? Math.max(0, (maxDamage - damage) / maxDamage) : null;
});
</script>

<template>
  <button v-if="item" type="button" class="slot" :class="{ enchanted: item.enchantments?.length }" :aria-label="[place, item.name ?? name, item.count > 1 ? `× ${item.count}` : ''].filter(Boolean).join(' ')" @click="$emit('open')">
    <img v-if="icon" :src="icon" alt="" class="picture" />
    <!-- Drawn by the style: it is a picture, not the name of the button. -->
    <span v-else class="letters" :data-letters="name.slice(0, 2)" aria-hidden="true" />
    <span v-if="item.count > 1" class="amount" aria-hidden="true">{{ item.count }}</span>
    <span v-if="left !== null" class="wear" aria-hidden="true"><span :class="left > 0.5 ? 'fine' : left > 0.2 ? 'worn' : 'broken'" :style="{ width: `${left * 100}%` }" /></span>
  </button>
  <span v-else class="slot" aria-hidden="true" />
</template>

<style scoped>
.slot {
  position: relative;
  display: flex;
  align-items: center;
  justify-content: center;
  min-width: 0;
  aspect-ratio: 1;
  border: 1px solid var(--line);
  border-radius: 0.375rem;
  background: var(--raised);
  color: var(--strong);
}
.enchanted {
  border: 2px solid var(--spark);
}
.picture {
  width: 80%;
  height: 80%;
  object-fit: contain;
  image-rendering: pixelated;
}
.letters::before {
  content: attr(data-letters);
}
.letters {
  font-size: 0.75rem;
  font-weight: 600;
  text-transform: capitalize;
}
.amount {
  position: absolute;
  inset-inline-end: 1px;
  bottom: 0;
  padding: 0 1px;
  border-radius: 0.25rem;
  background: var(--card);
  font-size: 0.625rem;
  font-weight: 700;
  line-height: 1.2;
}
.wear {
  position: absolute;
  left: 10%;
  right: 10%;
  bottom: 2px;
  height: 3px;
  background: var(--line);
}
.wear > span {
  display: block;
  height: 100%;
}
.fine {
  background: var(--good);
}
.worn {
  background: var(--warn);
}
.broken {
  background: var(--bad);
}
</style>
