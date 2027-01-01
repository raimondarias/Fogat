<script setup lang="ts">
import { Pencil, Trash2 } from 'lucide-vue-next';
import { ref } from 'vue';

import { confirm, run } from '../feedback';
import { native } from '../here';
import { s, t } from '../i18n';
import { ask, link, type Server } from '../link';
import { goHome } from '../route';
import Sheet from './Sheet.vue';

/** What only its owner does, and where it is: here, this phone. */
const props = defineProps<{ server: Server }>();
const naming = ref(false);
const name = ref('');
const working = ref(false);

const again = async () => void (link.servers = (await ask({ do: 'servers' })) as Server[]);
function startNaming() {
  [name.value, naming.value] = [props.server.name, true];
}
async function rename() {
  working.value = true;
  const done = await run(async () => {
    await native('rename_server', { serverId: props.server.id, name: name.value.trim() });
    await again();
  });
  if (done) naming.value = false;
  working.value = false;
}
async function remove() {
  const { id, name: called, running } = props.server;
  const text = running ? `${s('delete.running')} ${t('here.deleteText')}` : t('here.deleteText');
  if (!(await confirm({ title: s('delete.title', { name: called }), text, yes: s('serverMenu.delete'), danger: true }))) return;
  working.value = true;
  await run(async () => {
    await native('delete_server', { serverId: id, deleteFiles: true });
    goHome();
    await again();
  }, s('delete.done', { name: called }));
  working.value = false;
}
</script>

<template>
  <ul class="list">
    <li>
      <button type="button" class="item row" :disabled="working" @click="startNaming"><Pencil :size="20" aria-hidden="true" />{{ t('pcs.rename') }}</button>
    </li>
    <li>
      <button type="button" class="item row remove" :disabled="working || server.busy" @click="remove"><Trash2 :size="20" aria-hidden="true" />{{ s('delete.button') }}</button>
    </li>
  </ul>
  <Transition name="sheet" appear>
    <Sheet v-if="naming" :title="t('pcs.rename')" @close="naming = false">
      <form class="stack" @submit.prevent="rename">
        <input v-model="name" class="field" type="text" dir="auto" maxlength="60" autocomplete="off" :aria-label="t('pcs.rename')" />
        <button type="submit" class="button main wide" :disabled="working || !name.trim()">{{ t('save.save') }}</button>
        <button type="button" class="button wide" @click="naming = false">{{ t('common.cancel') }}</button>
      </form>
    </Sheet>
  </Transition>
</template>

<style scoped>
.remove {
  color: var(--bad);
}
</style>
