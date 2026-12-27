<script setup lang="ts">
import { Check, Plus } from 'lucide-vue-next';
import { reactive } from 'vue';

import { t, type TextKey } from '../i18n';
import { choose, isThere, link } from '../link';
import Sheet from './Sheet.vue';

/** The PCs of this phone: change from one to another, or add one more. */
const emit = defineEmits<{ close: []; add: [] }>();

const there = reactive<Record<string, boolean | null>>({});
for (const { room } of link.pcs) if (room !== link.room) void isThere(room).then((yes) => (there[room] = yes));

function look(room: string): { on: boolean; text: TextKey } {
  const yes = room !== link.room ? there[room] : link.phase === 'online' ? true : link.phase === 'pcOff' ? false : link.phase === 'noNetwork' ? null : undefined;
  if (yes === undefined) return { on: false, text: 'pcs.unknown' };
  return { on: yes === true, text: yes ? 'pcs.on' : yes === null ? 'trouble.noNetwork' : 'pcs.off' };
}
function go(room: string) {
  emit('close');
  void choose(room);
}
</script>

<template>
  <Sheet :title="t('pcs.title')" @close="emit('close')">
    <ul class="stack">
      <li v-for="pc in link.pcs" :key="pc.room">
        <button type="button" class="pc row" :aria-current="pc.room === link.room" @click="go(pc.room)">
          <span class="dot" :class="look(pc.room).on ? 'on' : ''" />
          <span class="grow">
            <span class="name cut" dir="auto">{{ pc.name }}</span>
            <span class="soft small line">{{ t(look(pc.room).text) }}</span>
          </span>
          <Check v-if="pc.room === link.room" :size="20" class="mark" aria-hidden="true" />
        </button>
      </li>
    </ul>
    <button type="button" class="button wide" @click="emit('add')"><Plus :size="20" aria-hidden="true" /> {{ t('pcs.add') }}</button>
    <button type="button" class="button wide" @click="emit('close')">{{ t('common.close') }}</button>
  </Sheet>
</template>

<style scoped>
.pc {
  width: 100%;
  padding: 0.75rem 1rem;
  border: 1px solid var(--line);
  border-radius: 1rem;
  text-align: start;
}
.pc[aria-current='true'] {
  background: var(--raised);
}
.name,
.line {
  display: block;
}
.name {
  color: var(--strong);
  font-weight: 500;
}
.mark {
  color: var(--brand);
}
</style>
