<script setup lang="ts">
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { computed, onMounted, onUnmounted, ref, watch } from 'vue';

import { remoteDecide, remoteOverview, type AskingPhone, type PhoneRole } from '../api';
import { privateValue } from '../composables/privacy';
import { toast } from '../composables/feedback';
import { run } from '../composables/servers';
import { t } from '../i18n';
import ModalWindow from './ModalWindow.vue';
import PhoneRoles from './PhoneRoles.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

/** New phones ask here, over any page, one after another. */
const all = ref<AskingPhone[]>([]);
const now = computed(() => all.value[0]);
/** Chosen on purpose every time: nothing is allowed by default. */
const role = ref<PhoneRole | ''>('');
const working = ref(false);
watch(() => now.value?.id, () => (role.value = ''));

async function decide(answer: PhoneRole | null) {
  const who = now.value;
  if (!who) return;
  working.value = true;
  const done = who.guest ? t('access.accepted', { name: who.guest.name }) : t('phones.accepted', { name: who.name });
  await run(() => remoteDecide(who.id, answer), answer ? done : undefined);
  working.value = false;
}

let unlisten: UnlistenFn | undefined;
/** Nobody had to accept them, so at least it is said. */
let unlistenJoined: UnlistenFn | undefined;
onMounted(async () => {
  unlisten = await listen<AskingPhone[]>('remote-asking', ({ payload }) => (all.value = payload));
  unlistenJoined = await listen<{ name: string; server: string }>('guest-joined', ({ payload }) =>
    toast('success', t('access.joined', { name: privateValue(payload.name), server: payload.server })),
  );
  remoteOverview().then((o) => (all.value = o.asking), () => undefined);
});
onUnmounted(() => {
  unlisten?.();
  unlistenJoined?.();
});
</script>

<template>
  <ModalWindow v-if="now" :key="now.id" :title="now.guest ? t('access.askTitle', { name: privateValue(now.guest.name) }) : t('phones.askTitle', { name: privateValue(now.name) })" @close="decide(null)">
    <div class="flex flex-col gap-5 overflow-y-auto p-6">
      <div>
        <p class="m-0 leading-relaxed">{{ now.guest ? t('access.askText', { name: privateValue(now.guest.name), device: privateValue(now.name) }) : t('phones.askText') }}</p>
        <p class="m-0 mt-3 text-4xl font-bold tabular-nums text-contrast">{{ privateValue(now.number) }}</p>
      </div>
      <!-- What a guest may do was already decided. -->
      <PhoneRoles v-if="!now.guest" v-model="role" />
      <div class="flex flex-wrap items-center justify-end gap-2">
        <p v-if="all.length > 1" class="m-0 me-auto text-sm text-secondary">{{ t('phones.more', { count: all.length - 1 }) }}</p>
        <Button :disabled="working" @click="decide(null)">{{ t('phones.refuse') }}</Button>
        <Button type="colored" :disabled="(!role && !now.guest) || working" @click="now.guest ? decide('view') : role && decide(role)">{{ t('phones.accept') }}</Button>
      </div>
    </div>
  </ModalWindow>
</template>
