<script setup lang="ts">
import { LoaderCircle } from 'lucide-vue-next';
import { computed, ref, watch } from 'vue';

import { groupProperties, propertyOf } from '../../../../desktop-frontend/src/properties';
import SettingsList, { type Group, type Row } from '../../components/SettingsList.vue';
import { confirm, run } from '../../feedback';
import { s, sOptional, t } from '../../i18n';
import { ask, link, type Server } from '../../link';
import { useAnswer } from './load';
import Waiting from './Waiting.vue';

const props = defineProps<{ server: Server }>();
const { data, failed, load } = useAnswer<Record<string, string>>(() => ({ do: 'properties', server: props.server.id }));

const saved = computed(() => {
  const map = data.value ?? {};
  const keys = groupProperties(map).flatMap((group) => group.keys);
  return Object.fromEntries(keys.map((key) => [key, map[key] ?? propertyOf(key, map).initial ?? '']));
});
function row(key: string): Row {
  const property = propertyOf(key, saved.value);
  const base = { id: key, name: key, label: sOptional(`prop.${key}`), hint: sOptional(`prop.${key}.hint`) };
  if (property.type === 'number') return { ...base, type: 'number', min: property.min, max: property.max };
  if (property.type === 'select') {
    // A value Fogat does not know must not be lost by showing another one.
    const options = [...new Set([...property.options, saved.value[key] ?? ''])].filter(Boolean);
    return { ...base, type: 'select', options: options.map((value) => ({ value, label: sOptional(`value.${value}`) ?? value })) };
  }
  return { ...base, type: property.type === 'switch' ? 'switch' : 'text' };
}
const groups = computed<Group[]>(() => groupProperties(saved.value).map(({ group, keys }) => ({ title: s(`props.group.${group}`), rows: keys.map(row) })));

async function save(changes: Record<string, string>) {
  const good = await run(() => ask({ do: 'saveProperties', server: props.server.id, changes }), t('save.done'));
  if (good) await load();
  return good;
}

const stopping = ref(false);
async function stop() {
  const who = props.server.players.length;
  const yes = await confirm({ title: t('power.stopTitle'), text: who ? t('power.playing', { count: who }) : t('power.saved'), yes: t('power.stop') });
  if (!yes) return;
  stopping.value = true;
  await run(() => ask({ do: 'power', server: props.server.id, action: 'stop' }));
  stopping.value = false;
}
// The server rewrites its settings when it stops.
watch(() => props.server.running, () => void load());
</script>

<template>
  <Waiting v-if="!data" :failed="failed" @retry="load" />
  <div v-else class="stack">
    <section v-if="server.running" class="card stack">
      <p>{{ s('props.stopFirst') }}</p>
      <button type="button" class="button" :disabled="stopping || server.busy || link.phase !== 'online'" @click="stop">
        <LoaderCircle v-if="stopping" class="spin" :size="20" aria-hidden="true" />{{ stopping ? t('power.stopping') : t('power.stop') }}
      </button>
    </section>
    <SettingsList :groups="groups" :saved="saved" :disabled="server.running || server.busy" :search="s('props.search')" :none="s('props.noResults')" :save="save" />
  </div>
</template>
