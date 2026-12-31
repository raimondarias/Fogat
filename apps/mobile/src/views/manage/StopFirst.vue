<script setup lang="ts">
import { LoaderCircle } from 'lucide-vue-next';
import { ref } from 'vue';

import { confirm, run } from '../../feedback';
import { t } from '../../i18n';
import { ask, link, may, mustStop, type Server } from '../../link';

/** Says that the server has to be off for this, and turns it off. */
const props = defineProps<{ server: Server; text: string }>();
const stopping = ref(false);
async function stop() {
  const who = props.server.players.length;
  const yes = await confirm({ title: t('power.stopTitle'), text: who ? t('power.playing', { count: who }) : t('power.saved'), yes: t('power.stop') });
  if (!yes) return;
  stopping.value = true;
  await run(() => ask({ do: 'power', server: props.server.id, action: 'stop' }));
  stopping.value = false;
}
</script>

<template>
  <section v-if="mustStop(server)" class="card stack">
    <p>{{ text }}</p>
    <button v-if="may(server.id, 'power')" type="button" class="button" :disabled="stopping || server.busy || link.phase !== 'online'" @click="stop">
      <LoaderCircle v-if="stopping" class="spin" :size="20" aria-hidden="true" />{{ stopping ? t('power.stopping') : t('power.stop') }}
    </button>
  </section>
</template>
