<script setup lang="ts">
import { LoaderCircle, Plus, RefreshCw, Trash2 } from 'lucide-vue-next';
import { computed, ref, watch } from 'vue';

import PickFiles from '../../components/PickFiles.vue';
import ProjectIcon from '../../components/ProjectIcon.vue';
import Sheet from '../../components/Sheet.vue';
import Switch from '../../components/Switch.vue';
import { confirm, run, toast } from '../../feedback';
import { inside, native } from '../../here';
import { formatSize, s, t } from '../../i18n';
import { ask, link, mustStop, type Content, type ContentUpdate, type Installed, type Server } from '../../link';
import BrowseSheet from './BrowseSheet.vue';
import { useAnswer } from './load';
import StopFirst from './StopFirst.vue';
import Waiting from './Waiting.vue';

const props = defineProps<{ server: Server }>();
const { data, failed, load, set } = useAnswer<Content>(() => ({ do: 'content', server: props.server.id }));
// It may have been changed from the PC.
watch(() => props.server.busy, (busy) => busy || void load());

/** New version of each file that has one. */
const updates = ref<Record<string, string>>({});
let round = 0;
watch(
  () => data.value?.installed.map((one) => `${one.fileName}/${one.versionId}`).join('|'),
  async (files) => {
    const mine = ++round;
    if (!files) return;
    try {
      const all = (await ask({ do: 'contentUpdates', server: props.server.id })) as ContentUpdate[];
      if (mine === round) updates.value = Object.fromEntries(all.map((one) => [one.fileName, one.versionNumber]));
    } catch {
      // The list is still useful without them.
    }
  },
);

/** The file being worked on, or `all`. */
const working = ref<string | null>(null);
const locked = computed(() => mustStop(props.server) || props.server.busy || working.value !== null || link.phase !== 'online');
const baseName = (item: Installed) => item.fileName.replace(/\.disabled$/i, '');
const nameOf = (item: Installed) => item.title ?? baseName(item);
const iconOf = (item: Installed) => data.value?.icons[item.projectId ?? ''];
const installed = computed(() => data.value?.installed.flatMap((one) => one.projectId ?? []) ?? []);
const updatable = computed(() => data.value?.installed.filter((one) => updates.value[one.fileName]) ?? []);
const filter = ref('');
const shown = computed(() => {
  const all = data.value?.installed ?? [];
  const text = all.length > 8 ? filter.value.trim().toLowerCase() : '';
  return all.filter((one) => `${one.title ?? ''} ${one.fileName}`.toLowerCase().includes(text));
});
const chosen = ref<Installed | null>(null);
const browsing = ref(false);

const addFiles = (paths: string[]) => native('add_local_mods', { serverId: props.server.id, paths }).finally(load);
async function act(key: string, work: () => Promise<unknown>) {
  working.value = key;
  await run(work);
  await load();
  working.value = null;
}
function setEnabled(item: Installed, on: boolean) {
  if (!data.value) return;
  // Shown at once; if the PC refuses, loading puts it back.
  set({ ...data.value, installed: data.value.installed.map((one) => (one === item ? { ...one, enabled: on } : one)) });
  void act(item.fileName, () => ask({ do: 'enableContent', server: props.server.id, file: item.fileName, on }));
}
async function update(key: string, files: string[], done: () => string) {
  chosen.value = null;
  working.value = key;
  const worked = await run(() => ask({ do: 'updateContent', server: props.server.id, files }));
  if (worked) updates.value = Object.fromEntries(Object.entries(updates.value).filter(([file]) => !files.includes(file)));
  await load();
  working.value = null;
  if (worked) toast('good', done());
}
function updateOne(item: Installed) {
  const name = nameOf(item);
  return update(item.fileName, [item.fileName], () => s('content.updated', { name }));
}
const updateAll = () => {
  const files = updatable.value.map((one) => one.fileName);
  return update('all', files, () => s(`content.updatedAll.${files.length === 1 ? 'one' : 'other'}`, { count: files.length }));
};
async function remove(item: Installed) {
  chosen.value = null;
  const name = nameOf(item);
  const yes = await confirm({ title: s('content.removeTitle', { name }), text: s('content.removeText'), yes: s('content.remove'), danger: true });
  if (!yes) return;
  working.value = item.fileName;
  await run(() => ask({ do: 'removeContent', server: props.server.id, file: item.fileName }), s('content.removed', { name }));
  await load();
  working.value = null;
}
</script>

<template>
  <Waiting v-if="!data" :failed="failed" @retry="load" />
  <div v-else class="stack">
    <StopFirst :server="server" :text="s('content.stopFirst')" />
    <button type="button" class="button main wide" :disabled="link.phase !== 'online'" @click="browsing = true"><Plus :size="20" aria-hidden="true" />{{ t('players.add') }}</button>
    <PickFiles v-if="inside" :label="s('content.addPlugin')" :disabled="locked" :use="addFiles" :done="(count) => s(`content.added.${count === 1 ? 'one' : 'other'}`, { count })" />
    <button v-if="updatable.length" type="button" class="button wide" :disabled="locked" @click="updateAll">
      <LoaderCircle v-if="working === 'all'" class="spin" :size="20" aria-hidden="true" /><RefreshCw v-else :size="20" aria-hidden="true" />{{ s('content.updateAll', { count: updatable.length }) }}
    </button>
    <section v-if="!data.installed.length" class="stack">
      <h2>{{ s('content.emptyTitle') }}</h2>
      <p class="soft">{{ s('content.emptyText') }}</p>
    </section>
    <template v-else>
      <input v-if="data.installed.length > 8" v-model="filter" class="field" type="search" autocomplete="off" autocapitalize="none" spellcheck="false" :aria-label="s('content.filter')" :placeholder="s('content.filter')" />
      <p v-if="!shown.length" class="soft">{{ s('content.noResults') }}</p>
      <ul v-else class="list">
        <li v-for="item in shown" :key="baseName(item)" class="content-row">
          <button type="button" class="item row grow" @click="chosen = item">
            <LoaderCircle v-if="working === item.fileName" :size="20" class="spin busy" aria-hidden="true" />
            <ProjectIcon v-else :url="iconOf(item)" :class="{ off: !item.enabled }" />
            <span class="grow" :class="{ off: !item.enabled }">
              <span class="name">{{ nameOf(item) }}</span>
              <span class="soft small line">{{ formatSize(item.sizeBytes) }}<template v-if="!item.projectId"> · {{ s('content.manual') }}</template></span>
              <span v-if="updates[item.fileName]" class="tag new">{{ s('content.updateTo', { version: updates[item.fileName] ?? '' }) }}</span>
            </span>
          </button>
          <Switch :model-value="item.enabled" :disabled="locked" :aria-label="s('content.enable', { name: nameOf(item) })" @update:model-value="setEnabled(item, $event)" />
        </li>
      </ul>
    </template>
    <Transition name="sheet" appear>
      <Sheet v-if="chosen" :title="nameOf(chosen)" @close="chosen = null">
        <p v-if="mustStop(server)" class="soft small">{{ s('content.stopFirst') }}</p>
        <ul class="list">
          <li v-if="updates[chosen.fileName]"><button type="button" class="item row" :disabled="locked" @click="updateOne(chosen)"><RefreshCw :size="20" aria-hidden="true" />{{ s('content.updateTo', { version: updates[chosen.fileName] ?? '' }) }}</button></li>
          <li><button type="button" class="item row wrong" :disabled="locked" @click="remove(chosen)"><Trash2 :size="20" aria-hidden="true" />{{ s('content.remove') }}</button></li>
        </ul>
      </Sheet>
    </Transition>
    <Transition name="sheet" appear>
      <BrowseSheet v-if="browsing" :server="server.id" kind="mod" :java-beta="server.kind === 'Soulshale'" :installed="installed" :locked="locked" :stop-text="s('content.stopFirst')" @close="browsing = false" @changed="load" />
    </Transition>
  </div>
</template>

<style scoped>
.content-row {
  display: flex;
  align-items: center;
  padding-inline-end: 1rem;
}
.busy {
  width: 2.5rem;
  color: var(--brand);
}
.name {
  display: block;
  color: var(--strong);
  font-weight: 500;
  overflow-wrap: anywhere;
}
.line {
  display: block;
}
.new {
  display: inline-block;
  margin-top: 0.25rem;
  color: var(--warn);
  overflow-wrap: anywhere;
}
.off {
  opacity: 0.55;
}
.wrong {
  color: var(--bad);
}
</style>
