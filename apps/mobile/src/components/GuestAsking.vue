<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue';

import { run } from '../feedback';
import { bridge, native } from '../here';
import { loadSettingTexts, locale, s } from '../i18n';
import Sheet from './Sheet.vue';

/** New devices of the people with access ask here, one after another. */
interface Asking {
  id: number;
  name: string;
  number: string;
  guest: { person: string; name: string } | null;
}
const all = ref<Asking[]>([]);
// Nothing here shows the code with which a phone of one's own would ask.
const now = computed(() => all.value.find((one) => one.guest));
const working = ref(false);
const ready = ref(false);
watch([now, locale], async () => {
  if (!now.value) return;
  await loadSettingTexts().catch(() => undefined);
  ready.value = true;
});

async function decide(yes: boolean) {
  const who = now.value;
  if (!who?.guest || working.value) return;
  working.value = true;
  await run(() => native('remote_decide', { id: who.id, role: yes ? 'view' : null }), yes ? s('access.accepted', { name: who.guest.name }) : undefined);
  working.value = false;
}

let stop: (() => void) | undefined;
let gone = false;
const look = () => document.hidden || void native<{ asking: Asking[] }>('remote_overview').then((o) => (all.value = o.asking), () => undefined);
onMounted(async () => {
  look();
  document.addEventListener('visibilitychange', look);
  const off = await bridge?.event.listen<Asking[]>('remote-asking', ({ payload }) => (all.value = payload));
  if (gone) off?.();
  else stop = off;
});
onUnmounted(() => {
  gone = true;
  stop?.();
  document.removeEventListener('visibilitychange', look);
});
</script>

<template>
  <Transition name="sheet" appear>
    <Sheet v-if="now?.guest && ready" :key="now.id" :title="s('access.askTitle', { name: now.guest.name })" @close="decide(false)">
      <p>{{ s('access.askText', { name: now.guest.name, device: now.name }) }}</p>
      <p class="number">{{ now.number }}</p>
      <div class="row">
        <button type="button" class="button grow" :disabled="working" @click="decide(false)">{{ s('phones.refuse') }}</button>
        <button type="button" class="button main grow" :disabled="working" @click="decide(true)">{{ s('phones.accept') }}</button>
      </div>
    </Sheet>
  </Transition>
</template>

<style scoped>
.number {
  color: var(--strong);
  font-size: 2.25rem;
  font-weight: 700;
  font-variant-numeric: tabular-nums;
}
</style>
