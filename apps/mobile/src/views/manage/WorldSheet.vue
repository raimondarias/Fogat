<script setup lang="ts">
import { Check, Trash2 } from 'lucide-vue-next';

import Sheet from '../../components/Sheet.vue';
import { s } from '../../i18n';
import type { World } from '../../link';
import DatapackList from './DatapackList.vue';

/** What can be done with one world. Bedrock has no datapacks. */
defineProps<{ server: number; world: World; datapacks: boolean; mustStop: boolean; locked: boolean; stopText: string }>();
const emit = defineEmits<{ use: []; remove: []; close: [] }>();
</script>

<template>
  <Sheet :title="world.name" @close="emit('close')">
    <p v-if="mustStop" class="soft small">{{ stopText }}</p>
    <ul class="list">
      <li v-if="world.active"><p class="item row used"><Check :size="20" aria-hidden="true" />{{ s('worlds.inUse') }}</p></li>
      <template v-else>
        <li><button type="button" class="item row" :disabled="locked" @click="emit('use')"><Check :size="20" aria-hidden="true" />{{ s('worlds.use') }}</button></li>
        <li><button type="button" class="item row wrong" :disabled="locked" @click="emit('remove')"><Trash2 :size="20" aria-hidden="true" />{{ s('worlds.delete') }}</button></li>
      </template>
    </ul>
    <DatapackList v-if="datapacks" :server="server" :world="world.name" :locked="locked" :stop-text="stopText" />
  </Sheet>
</template>

<style scoped>
.used {
  color: var(--good);
}
.wrong {
  color: var(--bad);
}
</style>
