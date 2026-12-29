<script setup lang="ts">
import { SearchIcon } from '@orbiont/assets';
import { computed, onMounted, ref, watch } from 'vue';
import { RouterLink } from 'vue-router';

import * as api from '../../api';
import SaveBar from '../../components/SaveBar.vue';
import SettingRow from '../../components/SettingRow.vue';
import Select from '../../components/Select.vue';
import StopFirst from '../../components/StopFirst.vue';
import { applyConfig, formatOf, parseConfig, type ConfigEntry } from '../../configFormat';
import { guardUnsaved } from '../../composables/feedback';
import { refreshServers, run, useServer } from '../../composables/servers';
import { t, tOptional, type TextKey } from '../../i18n';
import { groupProperties, propertyOf } from '../../properties';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

const props = defineProps<{ serverId: number }>();
const { state } = useServer(() => props.serverId);

const MAIN = 'server.properties';
const files = ref<string[]>([MAIN]);
const current = ref(MAIN);
/** Named after what they set, not after their file. */
const options = computed(() =>
  files.value.map((file) => {
    if (file === MAIN) return { value: file, label: t('tabs.properties') };
    const name = file.split('/').pop() ?? file;
    return { value: file, label: tOptional(`config.${name}.name`) ?? name };
  }),
);
const query = ref('');
const loading = ref(true);
const saving = ref(false);
/** Values as they are on disk and as they are on screen, by setting id. */
const saved = ref<Record<string, string>>({});
const values = ref<Record<string, string>>({});
const entries = ref<ConfigEntry[]>([]);
const source = ref<api.TextFile | null>(null);

interface Row {
  id: string;
  name: string;
  label?: string;
  hint?: string;
  type: 'switch' | 'number' | 'text' | 'secret' | 'select';
  options?: { value: string; label: string }[];
  min?: number;
  max?: number;
}

const locked = computed(
  () => Boolean(state.value?.busy) || (current.value === MAIN && Boolean(state.value?.running)),
);
const changed = computed(() =>
  Object.keys(values.value).filter((id) => values.value[id] !== saved.value[id]),
);

function propertyRow(key: string): Row {
  const property = propertyOf(key, saved.value);
  const row: Row = {
    id: key,
    name: key,
    label: tOptional(`prop.${key}`),
    hint: tOptional(`prop.${key}.hint`),
    type: property.type,
  };
  if (property.type === 'number') return { ...row, min: property.min, max: property.max };
  if (property.type === 'select') {
    // A value Fogat does not know must not be lost by showing another one.
    const options = [...new Set([...property.options, saved.value[key] ?? ''])].filter(Boolean);
    row.options = options.map((value) => ({ value, label: tOptional(`value.${value}`) ?? value }));
  }
  return row;
}

const groups = computed<{ title: string; rows: Row[] }[]>(() => {
  const all: { title: string; rows: Row[] }[] =
    current.value === MAIN
      ? groupProperties(saved.value).map(({ group, keys }) => ({
          title: t(`props.group.${group}` as TextKey),
          rows: keys.map(propertyRow),
        }))
      : [...new Set(entries.value.map((entry) => entry.section[0] ?? ''))].map((section) => ({
          title: section || t('props.group.general'),
          rows: entries.value
            .filter((entry) => (entry.section[0] ?? '') === section)
            .map((entry) => ({
              id: entry.id,
              name: [...entry.section.slice(1), entry.key].join(' › '),
              hint: entry.comment || undefined,
              type: entry.type,
            })),
        }));
  const words = query.value.toLowerCase().split(/\s+/).filter(Boolean);
  if (!Object.keys(saved.value).length) return [];
  if (!words.length) return all;
  return all
    .map((group) => ({
      ...group,
      rows: group.rows.filter((row) => {
        const text = `${group.title} ${row.name} ${row.label ?? ''} ${row.hint ?? ''}`.toLowerCase();
        return words.every((word) => text.includes(word));
      }),
    }))
    .filter((group) => group.rows.length);
});

const invalid = computed(() =>
  changed.value.some((id) => {
    const value = values.value[id] ?? '';
    if (current.value === MAIN) {
      const property = propertyOf(id, saved.value);
      if (property.type !== 'number') return false;
      const number = Number(value);
      return !/^-?\d+$/.test(value.trim()) || number < property.min || number > property.max;
    }
    const entry = entries.value.find((item) => item.id === id);
    return entry?.type === 'number' && !/^-?\d+(\.\d+)?$/.test(value.trim());
  }),
);

async function load() {
  const file = current.value;
  loading.value = true;
  await run(async () => {
    if (file === MAIN) {
      const map = await api.getProperties(props.serverId);
      if (current.value !== file) return;
      const initial = Object.fromEntries(
        groupProperties(map)
          .flatMap((group) => group.keys)
          .map((key) => [key, map[key] ?? propertyOf(key, map).initial ?? '']),
      );
      entries.value = [];
      saved.value = initial;
      values.value = { ...initial };
      return;
    }
    const opened = await api.readFile(props.serverId, file);
    if (current.value !== file) return;
    source.value = opened;
    showConfig();
  });
  loading.value = false;
}

function showConfig() {
  const format = formatOf(current.value);
  entries.value = format && source.value 
      ? // The file's own format number is not a setting.
        parseConfig(source.value.text, format).filter((entry) => !/^(_|config-)version$/.test(entry.key))
      : [];
  saved.value = Object.fromEntries(entries.value.map((entry) => [entry.id, entry.value]));
  values.value = { ...saved.value };
}

const { canLeave } = guardUnsaved(() => changed.value.length > 0);

async function openFile(file: string) {
  if (file === current.value || !(await canLeave())) return;
  current.value = file;
  query.value = '';
  await load();
}

async function save() {
  if (invalid.value || !changed.value.length) return;
  saving.value = true;
  const changes = Object.fromEntries(changed.value.map((id) => [id, (values.value[id] ?? '').trim()]));
  await run(async () => {
    if (current.value === MAIN) {
      // Starts from the file as it is now, so nothing else in it is lost.
      const next = { ...saved.value, ...(await api.getProperties(props.serverId)), ...changes };
      await api.saveProperties(props.serverId, next);
      if (changes['server-port'] && state.value?.tunnelEnabled) await api.tunnelEnable(props.serverId);
      await load();
      await refreshServers();
      return;
    }
    const format = formatOf(current.value);
    if (!format || !source.value) return;
    source.value = await api.writeFile(
      props.serverId,
      current.value,
      applyConfig(source.value.text, format, changes),
      source.value.revision,
    );
    showConfig();
  }, state.value?.running ? t('props.savedRestart') : t('settings.saved'));
  saving.value = false;
}

function reset() {
  values.value = { ...saved.value };
}

// The server rewrites its settings when it stops.
watch(
  () => state.value?.running,
  () => {
    if (!changed.value.length) void load();
  },
);
onMounted(async () => {
  void load();
  await run(async () => {
    const found = await api.listConfigFiles(props.serverId);
    files.value = [MAIN, ...found.filter(formatOf)];
  });
});
</script>

<template>
  <StopFirst
    v-if="current === MAIN && state?.running"
    :server-id="serverId"
    :text="t('props.stopFirst')"
    class="mb-4"
  />
  <p v-if="current !== MAIN" class="m-0 mb-4 text-secondary">
    {{ tOptional(`config.${current.split('/').pop()}`) ?? '' }}
    <RouterLink :to="{ query: { tab: 'files', file: current } }" class="link-button ms-2 align-middle">
      {{ t('props.asText') }}
    </RouterLink>
  </p>

  <div class="flex flex-wrap items-center gap-3">
    <Input
      v-model="query"
      type="search" clearable :clear-label="t('common.clear')"
      :icon="SearchIcon"
      wrapper-class="min-w-64 flex-1"
      :aria-label="t('props.search')"
      :placeholder="t('props.search')"
    />
    <Select
      v-if="files.length > 1"
      :model-value="current"
      :options="options"
      :aria-label="t('props.files')"
      class="w-64"
      @update:model-value="openFile"
    />
  </div>
  <p v-if="loading && !groups.length" class="text-secondary">{{ t('common.loading') }}</p>
  <p v-else-if="!groups.length" class="text-secondary" aria-live="polite">
    {{ query ? t('props.noResults') : t('props.noSettings') }}
  </p>
  <section v-for="group in groups" :key="`${current}-${group.title}`" class="panel mt-4 !py-3">
    <h2 class="panel-title break-words pt-1">{{ group.title }}</h2>
    <SettingRow
      v-for="row in group.rows"
      :key="row.id"
      v-model="values[row.id]"
      v-bind="row"
      :changed="values[row.id] !== saved[row.id]"
      :disabled="locked"
    />
  </section>
  <SaveBar :shown="changed.length > 0" :saving="saving" :disabled="invalid || locked" @save="save" @reset="reset" />
</template>
