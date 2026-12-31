<script setup lang="ts">
import { computed, watch } from 'vue';

import { groupProperties, propertyOf } from '../../../../desktop-frontend/src/properties';
import SettingsList, { type Group, type Row } from '../../components/SettingsList.vue';
import { run } from '../../feedback';
import { s, sOptional, t } from '../../i18n';
import { ask, mustStop, type Server } from '../../link';
import { useAnswer } from './load';
import StopFirst from './StopFirst.vue';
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

// The server rewrites its settings when it stops.
watch(() => props.server.running, () => void load());
</script>

<template>
  <Waiting v-if="!data" :failed="failed" @retry="load" />
  <div v-else class="stack">
    <StopFirst :server="server" :text="s('props.stopFirst')" />
    <SettingsList :groups="groups" :saved="saved" :disabled="mustStop(server) || server.busy" :search="s('props.search')" :none="s('props.noResults')" :save="save" />
  </div>
</template>
