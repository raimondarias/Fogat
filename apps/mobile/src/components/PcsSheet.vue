<script setup lang="ts">
import { Check, Monitor, Pencil, Plus, Smartphone, Users } from 'lucide-vue-next';
import { reactive, ref } from 'vue';

import { account, pending } from '../account';
import { run } from '../feedback';
import { app, HERE, inside } from '../here';
import { t, type TextKey } from '../i18n';
import { allowPc, canManageBack, choose, isThere, link, rename, stopPc } from '../link';
import Sheet from './Sheet.vue';
import Switch from './Switch.vue';

/** The PCs of this phone: change from one to another, or add one more. */
const emit = defineEmits<{ close: []; add: []; shared: [] }>();

const vFocus = { mounted: (field: HTMLInputElement) => field.select() };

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

const naming = ref<(typeof link.pcs)[number] | null>(null);
const name = ref('');
function startNaming(pc: (typeof link.pcs)[number]) {
  naming.value = pc;
  name.value = pc.name;
}
async function saveName() {
  const pc = naming.value;
  if (!pc) return;
  await run(() => rename(pc.room, name.value));
  naming.value = null;
}

/** A PC that does not know how is not offered, but one that could can always be stopped. */
const both = (pc: (typeof link.pcs)[number]) => app && !pc.guest && (pc.back || (pc.room === link.room && canManageBack()));
const changing = ref(false);
const tries = ref(0);
async function change(pc: (typeof link.pcs)[number]) {
  if (changing.value) return;
  changing.value = true;
  await run(() => (pc.back ? stopPc(pc.room) : allowPc()), t(pc.back ? 'both.stopped' : 'both.allowed', { pc: pc.name }));
  changing.value = false;
  // If it did not work, the switch goes back.
  tries.value++;
}
</script>

<template>
  <Sheet :title="t(naming ? 'pcs.rename' : app ? 'pcs.titleApp' : 'pcs.title')" @close="emit('close')">
    <form v-if="naming" class="stack" @submit.prevent="saveName">
      <input v-model="name" v-focus class="field" type="text" dir="auto" maxlength="40" autocomplete="off" :placeholder="naming.own" :aria-label="t('pcs.rename')" aria-describedby="name-help" />
      <p id="name-help" class="soft small">{{ t('pcs.renameHelp', { name: naming.own }) }}</p>
      <button type="submit" class="button main wide">{{ t('save.save') }}</button>
      <button type="button" class="button wide" @click="naming = null">{{ t('common.cancel') }}</button>
    </form>
    <template v-else>
      <ul class="stack">
        <li v-for="pc in link.pcs" :key="pc.room">
          <div class="row">
          <button type="button" class="pc row" :aria-current="pc.room === link.room" @click="go(pc.room)">
            <Monitor :size="20" :class="look(pc.room).on ? 'on' : 'soft'" aria-hidden="true" />
            <span class="grow">
              <span class="name cut" dir="auto">{{ pc.guest ? t('guest.servers', { name: pc.name }) : pc.name }}</span>
              <span class="soft small line">{{ t(look(pc.room).text) }}</span>
            </span>
            <Check v-if="pc.room === link.room" :size="20" class="mark" aria-hidden="true" />
          </button>
          <button type="button" class="icon" :aria-label="`${t('pcs.rename')}: ${pc.name}`" @click="startNaming(pc)"><Pencil :size="20" aria-hidden="true" /></button>
          </div>
          <label v-if="both(pc)" class="row both">
            <span class="grow small">{{ t('both.on') }}</span>
            <Switch :key="tries" :model-value="pc.back" :disabled="changing" @update:model-value="change(pc)" />
          </label>
        </li>
        <li v-if="app">
          <button type="button" class="pc row" :aria-current="inside" @click="go(HERE)">
            <Smartphone :size="20" aria-hidden="true" />
            <span class="grow">
              <span class="name cut">{{ t('pcs.here') }}</span>
              <span class="soft small line">{{ t('pcs.hereText') }}</span>
            </span>
            <Check v-if="inside" :size="20" class="mark" aria-hidden="true" />
          </button>
        </li>
      </ul>
      <button type="button" class="button wide" @click="emit('shared')"><Users :size="20" aria-hidden="true" /> {{ t('shared.title') }}<span v-if="account.person && pending()" class="count">{{ pending() }}<span class="sr"> {{ t('shared.new', { count: pending() }) }}</span></span></button>
      <button type="button" class="button wide" @click="emit('add')"><Plus :size="20" aria-hidden="true" /> {{ t('pcs.add') }}</button>
      <button type="button" class="button wide" @click="emit('close')">{{ t('common.close') }}</button>
    </template>
  </Sheet>
</template>

<style scoped>
.both {
  padding: 0.625rem 1rem 0;
}
.pc {
  flex: 1;
  width: 100%;
  min-width: 0;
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
.count {
  min-width: 1.5rem;
  padding: 0 0.4rem;
  border-radius: 1rem;
  background: var(--brand);
  color: var(--on-brand);
  font-size: 0.875rem;
}
.mark {
  color: var(--brand);
}
.on {
  color: var(--good);
}
</style>
