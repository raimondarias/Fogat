<script setup lang="ts">
import { computed, watch } from 'vue';

import { RULE_GROUPS, ruleKey, ruleLimits } from '../../../../desktop-frontend/src/composables/gamerules';
import SettingsList, { type Group, type Row } from '../../components/SettingsList.vue';
import { run } from '../../feedback';
import { s, sOptional, t } from '../../i18n';
import { ask, type GameRules, type RuleValue, type Server } from '../../link';
import { useAnswer } from './load';
import Waiting from './Waiting.vue';

const props = defineProps<{ server: Server }>();
const { data, failed, load, set } = useAnswer<GameRules>(() => ({ do: 'gamerules', server: props.server.id }));
const starting = computed(() => props.server.running && !props.server.ready);
const saved = computed(() => Object.fromEntries((data.value?.rules ?? []).map((rule) => [rule.id, String(rule.value)])));

function row({ id, value }: GameRules['rules'][number]): Row {
  const key = ruleKey(id);
  const base = { id, name: id, label: key && sOptional(`rule.${key}`), hint: key && sOptional(`rule.${key}.hint`) };
  if (typeof value === 'boolean') return { ...base, type: 'switch' };
  const [min, max] = ruleLimits(id);
  return { ...base, type: 'number', min, max };
}
const groups = computed<Group[]>(() => {
  const rows = (data.value?.rules ?? []).map(row);
  const known = RULE_GROUPS.map(({ title, keys }) => ({
    title: s(title),
    rows: (keys as readonly string[]).flatMap((key) => rows.filter((one) => ruleKey(one.id) === key)),
  }));
  return [...known, { title: s('gamerules.group.other'), rows: rows.filter((one) => !ruleKey(one.id)) }].filter((group) => group.rows.length);
});

const save = (changes: Record<string, string>) =>
  run(async () => {
    const typed = Object.entries(changes).map(([id, value]): [string, RuleValue] => [
      id,
      value === 'true' || value === 'false' ? value === 'true' : Number(value),
    ]);
    set((await ask({ do: 'saveGamerules', server: props.server.id, changes: Object.fromEntries(typed) })) as GameRules);
  }, t('save.done'));

watch([() => props.server.running, () => props.server.ready], () => starting.value || void load());
</script>

<template>
  <p v-if="starting" class="card">{{ s('gamerules.starting') }}</p>
  <Waiting v-else-if="!data" :failed="failed" @retry="load" />
  <p v-else-if="!data.created" class="card soft">{{ s('gamerules.noWorld') }}</p>
  <p v-else-if="!data.rules.length" class="card soft">{{ s('gamerules.none') }}</p>
  <div v-else class="stack">
    <p class="soft small">{{ s('gamerules.world', { world: data.world }) }} <template v-if="server.running">{{ s('gamerules.live') }}</template></p>
    <SettingsList :key="data.world" :groups="groups" :saved="saved" :disabled="server.busy" :search="s('gamerules.search')" :none="s('gamerules.noResults')" :save="save" />
  </div>
</template>
