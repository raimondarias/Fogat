<script setup lang="ts">
import { SearchIcon } from '@orbiont/assets';
import { computed, onMounted, ref, watch } from 'vue';

import * as api from '../../api';
import Notice from '../../components/Notice.vue';
import SaveBar from '../../components/SaveBar.vue';
import SettingRow from '../../components/SettingRow.vue';
import { guardUnsaved } from '../../composables/feedback';
import { RULE_GROUPS, ruleKey } from '../../composables/gamerules';
import { run, useServer } from '../../composables/servers';
import { t, tOptional } from '../../i18n';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

const props = defineProps<{ serverId: number }>();
const { state } = useServer(() => props.serverId);

const MAX = 2147483647;
/** The rest start at 0. For the fire, -1 means everywhere. */
const LIMITS: Record<string, [number, number]> = {
  fire_spread_radius_around_player: [-1, MAX],
  max_snow_accumulation_height: [0, 8],
  max_minecart_speed: [1, 1000],
  functioncommandlimit: [0, 10000],
  max_command_forks: [1, MAX],
  max_block_modifications: [1, MAX],
};
const data = ref<api.GameRules | null>(null);
const query = ref('');
const loading = ref(false);
const saving = ref(false);
/** Values as they are in the world and as they are on screen, by rule id. */
const saved = ref<Record<string, string>>({});
const values = ref<Record<string, string>>({});
/** Only the latest answer counts. */
let request = 0;

const starting = computed(() => Boolean(state.value?.running && !state.value.ready));
const locked = computed(() => saving.value || Boolean(state.value?.busy));
const changed = computed(() => Object.keys(values.value).filter((id) => values.value[id] !== saved.value[id]));

interface Row {
  id: string;
  name: string;
  label?: string;
  hint?: string;
  type: 'switch' | 'number';
  min?: number;
  max?: number;
  integer?: boolean;
}

function ruleRow({ id, value }: api.GameRules['rules'][number]): Row {
  const key = ruleKey(id);
  const row: Row = {
    id,
    name: id,
    label: key && tOptional(`rule.${key}`),
    hint: key && tOptional(`rule.${key}.hint`),
    type: typeof value === 'boolean' ? 'switch' : 'number',
  };
  if (row.type === 'switch') return row;
  const [min, max] = LIMITS[id.replace(/^minecraft:/, '')] ?? [0, MAX];
  return { ...row, min, max, integer: true };
}

const rows = computed(() => (data.value?.rules ?? []).map(ruleRow));

const groups = computed(() => {
  const words = query.value.toLowerCase().split(/\s+/).filter(Boolean);
  const found = rows.value.filter((row) => {
    const text = `${row.label ?? ''} ${row.name}`.toLowerCase();
    return words.every((word) => text.includes(word));
  });
  const known = RULE_GROUPS.map(({ title, keys }) => ({
    title: t(title),
    rows: keys.flatMap((key) => found.filter((row) => ruleKey(row.id) === key)),
  }));
  const other = { title: t('gamerules.group.other'), rows: found.filter((row) => !ruleKey(row.id)) };
  return [...known, other].filter((group) => group.rows.length);
});

const invalid = computed(() =>
  changed.value.some((id) => {
    const row = rows.value.find((item) => item.id === id);
    if (row?.type !== 'number') return false;
    const value = (values.value[id] ?? '').trim();
    return !/^-?\d+$/.test(value) || Number(value) < (row.min ?? 0) || Number(value) > (row.max ?? MAX);
  }),
);

/** Shows what was read. Unsaved changes stay, unless the world is another one. */
function show(next: api.GameRules, keep: boolean) {
  const unsaved = keep && data.value?.world === next.world ? changed.value.map((id) => [id, values.value[id]!] as const) : [];
  data.value = next;
  saved.value = Object.fromEntries(next.rules.map((rule) => [rule.id, String(rule.value)]));
  values.value = { ...saved.value };
  for (const [id, value] of unsaved) if (id in saved.value) values.value[id] = value;
}

async function load() {
  // While starting the world cannot be read yet.
  const current = ++request;
  if (starting.value) {
    loading.value = false;
    return;
  }
  loading.value = true;
  await run(async () => {
    const next = await api.readGamerules(props.serverId);
    if (current === request) show(next, true);
  });
  if (current === request) loading.value = false;
}

async function save() {
  if (invalid.value || starting.value || !changed.value.length) return;
  saving.value = true;
  const changes = Object.fromEntries(
    changed.value.map((id): [string, api.RuleValue] => {
      const value = (values.value[id] ?? '').trim();
      const isSwitch = rows.value.find((row) => row.id === id)?.type === 'switch';
      return [id, isSwitch ? value === 'true' : Number(value)];
    }),
  );
  await run(async () => {
    const next = await api.saveGamerules(props.serverId, changes);
    request++;
    loading.value = false;
    show(next, false);
  }, t('settings.saved'));
  saving.value = false;
}

function reset() {
  values.value = { ...saved.value };
}

guardUnsaved(() => changed.value.length > 0);

watch([() => state.value?.running, () => state.value?.ready], () => void load());
onMounted(load);
</script>

<template>
  <Notice v-if="starting">{{ t('gamerules.starting') }}</Notice>
  <p v-else-if="!data && loading" class="m-0 text-secondary" aria-live="polite">{{ t('common.loading') }}</p>
  <div v-else-if="!data">
    <Button @click="load">{{ t('common.retry') }}</Button>
  </div>
  <section v-else-if="!data.created" class="panel">
    <p class="m-0 text-secondary">{{ t('gamerules.noWorld') }}</p>
  </section>
  <p v-else-if="!data.rules.length" class="m-0 text-secondary">{{ t('gamerules.none') }}</p>
  <template v-else>
    <p class="m-0 mb-4 text-secondary">
      {{ t('gamerules.world', { world: data.world }) }}
      <template v-if="state?.running">{{ t('gamerules.live') }}</template>
    </p>
    <Input
      v-model="query"
      type="search" clearable :clear-label="t('common.clear')"
      :icon="SearchIcon"
      wrapper-class="w-full"
      :aria-label="t('gamerules.search')"
      :placeholder="t('gamerules.search')"
    />
    <p v-if="!groups.length" class="text-secondary" aria-live="polite">{{ t('gamerules.noResults') }}</p>
    <section v-for="group in groups" :key="group.title" class="panel mt-4 !py-3">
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
  </template>
  <SaveBar :shown="changed.length > 0" :saving="saving" :disabled="invalid || locked || starting" @save="save" @reset="reset" />
</template>
