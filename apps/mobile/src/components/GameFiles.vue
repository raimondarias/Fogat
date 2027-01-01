<script setup lang="ts">
import { Download } from 'lucide-vue-next';
import { ref } from 'vue';

import { run } from '../feedback';
import { t } from '../i18n';
import { link, takeGameFiles } from '../link';

/** Horizon reads the files of the person's own copy of the game, which is on a PC. */
const props = defineProps<{ name: string }>();
const emit = defineEmits<{ done: [] }>();
const pcs = link.pcs.filter((pc) => !pc.guest);
const done = ref<number | null>(null);

async function take(room: string) {
  done.value = 0;
  await run(async () => {
    await takeGameFiles(room, props.name, (part) => (done.value = part));
    emit('done');
  });
  done.value = null;
}
</script>

<template>
  <section class="card stack">
    <p>{{ t('horizon.needs') }}</p>
    <div v-if="done !== null" class="stack" role="status">
      <p class="soft small">{{ t('horizon.taking', { percent: Math.floor(done * 100) }) }}</p>
      <div class="track" role="progressbar" :aria-label="t('horizon.needs')" :aria-valuenow="Math.floor(done * 100)"><span :style="{ width: `${done * 100}%` }" /></div>
    </div>
    <p v-else-if="!pcs.length" class="soft small">{{ t('horizon.noPc') }}</p>
    <template v-else>
      <button v-for="pc in pcs" :key="pc.room" type="button" class="button main wide" @click="take(pc.room)"><Download :size="20" aria-hidden="true" />{{ t('horizon.take', { pc: pc.name }) }}</button>
    </template>
  </section>
</template>

<style scoped>
.track {
  height: 0.375rem;
  border-radius: 1rem;
  background: var(--raised);
  overflow: hidden;
}
.track > span {
  display: block;
  height: 100%;
  border-radius: inherit;
  background: var(--brand);
}
</style>
