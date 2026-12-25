<script setup lang="ts">
import { LoaderCircle, Plus, Trash2 } from 'lucide-vue-next';
import { computed, ref } from 'vue';

import ProjectIcon from '../../components/ProjectIcon.vue';
import { confirm, run } from '../../feedback';
import { formatSize, s, t } from '../../i18n';
import { ask, link, type Datapack } from '../../link';
import BrowseSheet from './BrowseSheet.vue';
import { useAnswer } from './load';
import Waiting from './Waiting.vue';

const props = defineProps<{ server: number; world: string; locked: boolean; stopText: string }>();
const { data, failed, load } = useAnswer<Datapack[]>(() => ({ do: 'datapacks', server: props.server, world: props.world }));
const installed = computed(() => data.value?.flatMap((one) => one.projectId ?? []) ?? []);
const nameOf = (pack: Datapack) => pack.title ?? pack.fileName.replace(/\.zip$/i, '');
const browsing = ref(false);
const working = ref<string | null>(null);
const busy = computed(() => props.locked || working.value !== null);

async function remove(pack: Datapack) {
  const name = nameOf(pack);
  const yes = await confirm({ title: s('content.removeTitle', { name }), text: s('worlds.removePackText'), yes: s('content.remove'), danger: true });
  if (!yes) return;
  working.value = pack.fileName;
  await run(() => ask({ do: 'removeDatapack', server: props.server, world: props.world, file: pack.fileName }), s('content.removed', { name }));
  await load();
  working.value = null;
}
</script>

<template>
  <section class="stack">
    <h3>{{ s('worlds.datapacks') }}</h3>
    <Waiting v-if="!data" :failed="failed" @retry="load" />
    <template v-else>
      <div v-if="!data.length">
        <p>{{ s('worlds.noPacksTitle') }}</p>
        <p class="soft small">{{ s('worlds.noPacksText') }}</p>
      </div>
      <ul v-else class="list packs">
        <li v-for="pack in data" :key="pack.fileName" class="item row">
          <ProjectIcon />
          <span class="grow">
            <span class="name">{{ nameOf(pack) }}</span>
            <span class="soft small line">{{ formatSize(pack.sizeBytes) }}</span>
            <span v-if="!pack.valid" class="small line warn">{{ s('worlds.badPack') }}</span>
          </span>
          <button type="button" class="icon wrong" :disabled="busy" :aria-label="`${s('content.remove')}: ${nameOf(pack)}`" @click="remove(pack)">
            <LoaderCircle v-if="working === pack.fileName" :size="20" class="spin" aria-hidden="true" /><Trash2 v-else :size="20" aria-hidden="true" />
          </button>
        </li>
      </ul>
      <button type="button" class="button wide" :disabled="link.phase !== 'online'" :aria-label="`${t('players.add')}: ${s('worlds.datapacks')}`" @click="browsing = true"><Plus :size="20" aria-hidden="true" />{{ t('players.add') }}</button>
    </template>
    <Transition name="sheet" appear>
      <BrowseSheet v-if="browsing" :server="server" kind="datapack" :world="world" :installed="installed" :locked="busy" :stop-text="stopText" @close="browsing = false" @changed="load" />
    </Transition>
  </section>
</template>

<style scoped>
.packs {
  flex-shrink: 0;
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
.warn {
  color: var(--warn);
}
.wrong {
  color: var(--bad);
}
.icon:disabled {
  opacity: 0.45;
}
</style>
