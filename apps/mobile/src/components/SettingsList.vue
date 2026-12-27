<script lang="ts">
export interface Row {
  id: string;
  /** As Minecraft calls it. */
  name: string;
  label?: string;
  hint?: string;
  type: 'switch' | 'number' | 'text' | 'select';
  options?: { value: string; label: string }[];
  min?: number;
  max?: number;
}
export interface Group {
  title: string;
  rows: Row[];
}
</script>

<script setup lang="ts">
import { Search } from 'lucide-vue-next';
import { computed, ref, watch } from 'vue';

import { s } from '../i18n';
import { link } from '../link';
import SaveBar from './SaveBar.vue';
import Switch from './Switch.vue';

/** Groups of settings that are saved together. */
const props = defineProps<{
  groups: Group[];
  saved: Record<string, string>;
  disabled: boolean;
  search: string;
  none: string;
  save: (changes: Record<string, string>) => Promise<boolean>;
}>();
const values = ref<Record<string, string>>({ ...props.saved });
// What the PC has now, with what is being changed here on top.
watch(
  () => props.saved,
  (now, before) => {
    const mine = Object.entries(values.value).filter(([id, value]) => id in now && value !== before[id]);
    values.value = { ...now, ...Object.fromEntries(mine) };
  },
);
const changed = computed(() => Object.keys(values.value).filter((id) => values.value[id] !== props.saved[id]));

const query = ref('');
const shown = computed(() => {
  const words = query.value.toLowerCase().split(/\s+/).filter(Boolean);
  return props.groups
    .map((group) => ({
      ...group,
      rows: group.rows.filter((row) => {
        const text = `${row.label ?? ''} ${row.name} ${row.hint ?? ''}`.toLowerCase();
        return words.every((word) => text.includes(word));
      }),
    }))
    .filter((group) => group.rows.length);
});

function isWrong(row: Row): boolean {
  if (row.type !== 'number' || values.value[row.id] === props.saved[row.id]) return false;
  const text = (values.value[row.id] ?? '').trim();
  return !/^-?\d+$/.test(text) || Number(text) < (row.min ?? -Infinity) || Number(text) > (row.max ?? Infinity);
}
const invalid = computed(() => props.groups.some((group) => group.rows.some(isWrong)));

const saving = ref(false);
async function save() {
  if (saving.value || invalid.value || props.disabled || !changed.value.length) return;
  saving.value = true;
  const changes = Object.fromEntries(changed.value.map((id) => [id, (values.value[id] ?? '').trim()]));
  if (await props.save(changes)) values.value = { ...values.value, ...changes };
  saving.value = false;
}
</script>

<template>
  <div class="stack">
    <label class="search">
      <Search :size="20" class="soft" aria-hidden="true" />
      <input v-model="query" type="search" class="field" enterkeyhint="search" autocomplete="off" :aria-label="search" :placeholder="search" />
    </label>
    <p v-if="!shown.length" class="card soft" aria-live="polite">{{ none }}</p>
    <section v-for="group in shown" :key="group.title" class="group">
      <h2>{{ group.title }}</h2>
      <ul class="list">
        <li v-for="row in group.rows" :key="row.id" :class="{ changed: values[row.id] !== saved[row.id] }">
          <component :is="row.type === 'switch' ? 'label' : 'div'" class="item setting" :class="{ tall: row.type !== 'switch' }">
            <component :is="row.type === 'switch' ? 'span' : 'label'" class="grow" :for="row.type === 'switch' ? undefined : `set-${row.id}`">
              <span class="label">{{ row.label ?? row.name }}</span>
              <span v-if="row.hint" class="soft small hint">{{ row.hint }}</span>
            </component>
            <Switch v-if="row.type === 'switch'" :model-value="values[row.id] === 'true'" :disabled="disabled || saving" @update:model-value="values[row.id] = String($event)" />
            <select v-else-if="row.type === 'select'" :id="`set-${row.id}`" v-model="values[row.id]" class="field" :disabled="disabled || saving">
              <option v-for="option in row.options" :key="option.value" :value="option.value">{{ option.label }}</option>
            </select>
            <input
              v-else
              :id="`set-${row.id}`"
              v-model="values[row.id]"
              class="field"
              type="text"
              :inputmode="row.type === 'number' && (row.min ?? -1) >= 0 ? 'numeric' : 'text'"
              :disabled="disabled || saving"
              :aria-invalid="isWrong(row)"
              autocomplete="off"
              autocapitalize="none"
              autocorrect="off"
              spellcheck="false"
            />
            <span v-if="isWrong(row)" class="small wrong" role="alert">{{ s('props.range', { min: row.min ?? '', max: row.max ?? '' }) }}</span>
          </component>
        </li>
      </ul>
    </section>
    <SaveBar :shown="changed.length > 0" :saving="saving" :disabled="invalid || disabled || link.phase !== 'online'" @save="save" @undo="values = { ...saved }" />
  </div>
</template>

<style scoped>
.search {
  position: relative;
  display: block;
}
.search svg {
  position: absolute;
  inset-inline-start: 0.875rem;
  top: 0.875rem;
}
.search .field {
  padding-inline-start: 2.75rem;
}
.group {
  display: flex;
  flex-direction: column;
  gap: 0.625rem;
  margin-top: 0.5rem;
}
.setting {
  display: flex;
  align-items: center;
  gap: 0.75rem;
  cursor: pointer;
}
.setting.tall {
  flex-direction: column;
  align-items: stretch;
  gap: 0.5rem;
  padding-bottom: 0.875rem;
  cursor: default;
}
.label {
  display: block;
  color: var(--strong);
  overflow-wrap: anywhere;
}
.hint {
  display: block;
  margin-top: 0.125rem;
}
.changed {
  box-shadow: inset 3px 0 var(--brand);
}
.wrong {
  color: var(--bad);
}
[aria-invalid='true'] {
  border-color: var(--bad);
}
.item .field:disabled {
  opacity: 0.55;
}
</style>
