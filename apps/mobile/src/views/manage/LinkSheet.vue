<script setup lang="ts">
import { Copy, Share2 } from 'lucide-vue-next';
import { ref } from 'vue';

import Sheet from '../../components/Sheet.vue';
import { confirm, run } from '../../feedback';
import { native } from '../../here';
import { formatDate, s, t } from '../../i18n';
import type { GuestLink, Guests } from './access';

/** An invitation link, to send it or to take it back. */
const props = defineProps<{ server: number; link: GuestLink }>();
const emit = defineEmits<{ saved: [next: Guests]; close: [] }>();

const working = ref(false);
const copy = () => run(() => navigator.clipboard.writeText(props.link.address), t('common.copied'));
const share = () => run(() => native('here_share', { text: props.link.address }));
async function remove() {
  if (!(await confirm({ title: s('access.linkRemove'), text: s('access.linkRemoveText'), yes: s('access.linkRemove'), danger: true }))) return;
  working.value = true;
  await run(async () => emit('saved', await native<Guests>('guest_link_remove', { server: props.server, id: props.link.id })), s('access.linkRemoved'));
  working.value = false;
}
</script>

<template>
  <Sheet :title="s('access.linkReady')" @close="emit('close')">
    <p>{{ s('access.linkOnce', { date: formatDate(link.expires * 1000) }) }}</p>
    <p class="card address" dir="ltr">{{ link.address }}</p>
    <div class="row">
      <button type="button" class="button grow" @click="copy"><Copy :size="20" aria-hidden="true" />{{ t('common.copy') }}</button>
      <button type="button" class="button main grow" @click="share"><Share2 :size="20" aria-hidden="true" />{{ t('access.share') }}</button>
    </div>
    <button type="button" class="button danger wide" :disabled="working" @click="remove">{{ s('access.linkRemove') }}</button>
  </Sheet>
</template>

<style scoped>
.address {
  overflow-wrap: anywhere;
  user-select: all;
}
</style>
