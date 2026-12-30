<script setup lang="ts">
import { RefreshCw, Trash2 } from 'lucide-vue-next';
import { computed, onMounted, onUnmounted, ref, shallowRef, watch } from 'vue';

import ItemSlot from '../components/ItemSlot.vue';
import Sheet from '../components/Sheet.vue';
import { confirm, run, toast } from '../feedback';
import { formatDate, loadSettingTexts, locale, problem, s, t } from '../i18n';
import { ask, can, link, onWelcome, type Item, type ItemPlace, type Looks, type PlayerState, type Server, type Worn } from '../link';
import Waiting from './manage/Waiting.vue';

/** How a player is and what they carry. */
const props = defineProps<{ server: Server; name: string }>();
defineEmits<{ close: [] }>();
const WORN: Worn[] = ['head', 'chest', 'legs', 'feet'];
const DIMENSIONS: Record<string, string> = { 'minecraft:overworld': 'players.overworld', 'minecraft:the_nether': 'players.nether', 'minecraft:the_end': 'players.end' };

/** `undefined` until the PC answers; `null` if they have never joined. */
const state = shallowRef<PlayerState | null | undefined>(undefined);
const failed = ref('');
const reading = ref(false);
let round = 0;
async function load() {
  const mine = ++round;
  [reading.value, failed.value] = [true, ''];
  try {
    await loadSettingTexts();
    const answer = (await ask({ do: 'inventory', server: props.server.id, name: props.name })) as PlayerState | null;
    if (mine !== round) return;
    state.value = answer;
    void pictures();
  } catch (error) {
    if (mine !== round) return;
    if (state.value === undefined) failed.value = problem(error);
    else toast('bad', problem(error));
  }
  reading.value = false;
}
onMounted(load);
onUnmounted(onWelcome(() => void load()));
watch(locale, load);
const connected = computed(() => props.server.players.some((p) => p.toLowerCase() === props.name.toLowerCase()));
watch(connected, load);

const looks = shallowRef<Looks>({ names: {}, icons: {}, enchantments: {} });
const asked = new Set<string>();
/** The first time the PC downloads them: what they carry is already on screen. */
async function pictures() {
  const items = new Set<string>();
  const enchantments = new Set<string>();
  const collect = (item: Item | null) => {
    if (!item) return;
    items.add(item.id);
    for (const one of item.enchantments ?? []) enchantments.add(one.id);
    item.contents?.forEach(collect);
  };
  const now = state.value;
  if (!now) return;
  [...now.inventory, ...now.enderChest, ...Object.values(now.equipment)].forEach(collect);
  const wanted = (ids: Set<string>, kind: string) => [...ids].filter((id) => /^[\w.:/-]+$/.test(id) && !id.includes('..') && !asked.has(kind + id));
  const [newItems, newEnchantments] = [wanted(items, 'i'), wanted(enchantments, 'e')];
  for (const id of newItems) asked.add(`i${id}`);
  for (const id of newEnchantments) asked.add(`e${id}`);
  while (newItems.length || newEnchantments.length) {
    try {
      const found = (await ask({ do: 'looks', server: props.server.id, items: newItems.splice(0, 400), enchantments: newEnchantments.splice(0, 200) })) as Looks;
      looks.value = {
        names: { ...looks.value.names, ...found.names },
        icons: { ...looks.value.icons, ...found.icons },
        enchantments: { ...looks.value.enchantments, ...found.enchantments },
      };
    } catch {
      // Without pictures it can still be read. Refreshing asks again.
      asked.clear();
      return;
    }
  }
}

/** `minecraft:diamond_sword` → `diamond sword`. */
const plain = (id: string) => id.replace(/^[^:]*:/, '').replaceAll('_', ' ');
const nameOf = (id: string) => looks.value.names[id] ?? plain(id);
const slotProps = (item: Item | null) => ({ item, name: item ? nameOf(item.id) : '', icon: item ? looks.value.icons[item.id] : undefined });
const at = (list: Item[] | undefined, slot: number) => list?.find((item) => item.slot === slot) ?? null;
const range = (from: number, length: number) => Array.from({ length }, (_, i) => from + i);

const stats = computed(() => {
  const now = state.value;
  if (!now) return [];
  const dimension = now.dimension && (DIMENSIONS[now.dimension] ? s(DIMENSIONS[now.dimension]!) : now.dimension);
  return [
    [s('players.health'), `${Math.ceil(now.health)}/20`],
    [s('players.food'), `${now.food}/20`],
    [t('inventory.level'), now.level],
    [s('players.gameModeLabel'), now.gameMode && s(`value.${now.gameMode}`)],
    [s('players.dimension'), dimension],
  ].filter(([, value]) => value !== null && value !== '');
});

const part = ref<'inventory' | 'ender'>('inventory');
const chosen = ref<{ item: Item; place: ItemPlace; slot: number } | null>(null);
const open = (item: Item | null | undefined, place: ItemPlace, slot: number) => item && (chosen.value = { item, place, slot });

function roman(value: number): string {
  if (value < 1 || value > 3999) return String(value);
  const marks: [number, string][] = [[1000, 'M'], [900, 'CM'], [500, 'D'], [400, 'CD'], [100, 'C'], [90, 'XC'], [50, 'L'], [40, 'XL'], [10, 'X'], [9, 'IX'], [5, 'V'], [4, 'IV'], [1, 'I']];
  let rest = value;
  let text = '';
  for (const [size, mark] of marks)
    while (rest >= size) {
      text += mark;
      rest -= size;
    }
  return text;
}

const taking = ref(false);
async function take() {
  const what = chosen.value;
  if (!what) return;
  const { item, place, slot } = what;
  const yes = await confirm({ title: s('players.takeTitle', { item: item.name ?? nameOf(item.id) }), text: s('players.takeText'), yes: s('players.takeAway'), danger: true });
  if (!yes) return;
  chosen.value = null;
  taking.value = true;
  const taken = await run(async () => {
    const after = (await ask({ do: 'takeItem', server: props.server.id, name: props.name, place, slot, item: item.id })) as PlayerState;
    round++;
    reading.value = false;
    state.value = after;
  }, s('players.itemRemoved'));
  taking.value = false;
  // It may have been moved: what is there now.
  if (!taken) await load();
}
</script>

<template>
  <Sheet :title="name" tall @close="$emit('close')">
    <Waiting v-if="state === undefined" :failed="failed" @retry="load" />
    <div v-else class="stack">
      <div class="row">
        <p class="grow soft small">{{ state?.savedAt ? s('players.savedAt', { date: formatDate(state.savedAt) }) : '' }}</p>
        <button type="button" class="button" :disabled="reading || link.phase !== 'online'" @click="load"><RefreshCw :size="20" :class="reading ? 'spin' : ''" aria-hidden="true" />{{ s('players.refresh') }}</button>
      </div>
      <p v-if="state === null" class="card">{{ s('players.neverSeen') }}</p>
      <template v-else>
        <p v-if="!connected" class="soft small">{{ t('inventory.offline') }}</p>
        <dl class="stats">
          <div v-for="[label, value] in stats" :key="String(label)">
            <dt class="soft small">{{ label }}</dt>
            <dd>{{ value }}</dd>
          </div>
        </dl>
        <div class="segments" role="group">
          <button type="button" :aria-pressed="part === 'inventory'" @click="part = 'inventory'">{{ s('players.inventory') }}</button>
          <button type="button" :aria-pressed="part === 'ender'" @click="part = 'ender'">{{ s('players.enderChest') }}</button>
        </div>
        <template v-if="part === 'inventory'">
          <section>
            <h3 class="label">{{ s('players.equipment') }}</h3>
            <div dir="ltr" class="slots">
              <ItemSlot v-for="place in WORN" :key="place" v-bind="slotProps(state.equipment[place])" :place="s(`players.place.${place}`)" @open="open(state.equipment[place], place, 0)" />
              <ItemSlot class="off" v-bind="slotProps(state.equipment.offhand)" :place="s('players.place.offhand')" @open="open(state.equipment.offhand, 'offhand', 0)" />
            </div>
          </section>
          <section>
            <h3 class="label">{{ s('players.inventory') }}</h3>
            <div dir="ltr" class="slots">
              <ItemSlot v-for="slot in range(9, 27)" :key="slot" v-bind="slotProps(at(state.inventory, slot))" @open="open(at(state.inventory, slot), 'inventory', slot)" />
            </div>
            <div dir="ltr" class="slots bar">
              <ItemSlot v-for="slot in range(0, 9)" :key="slot" v-bind="slotProps(at(state.inventory, slot))" @open="open(at(state.inventory, slot), 'inventory', slot)" />
            </div>
          </section>
        </template>
        <div v-else dir="ltr" class="slots">
          <ItemSlot v-for="slot in range(0, 27)" :key="slot" v-bind="slotProps(at(state.enderChest, slot))" @open="open(at(state.enderChest, slot), 'ender', slot)" />
        </div>
      </template>
    </div>

    <Transition name="sheet" appear>
      <Sheet v-if="chosen" :title="chosen.item.name ?? nameOf(chosen.item.id)" @close="chosen = null">
        <div>
          <p v-if="chosen.item.name" class="kind">{{ nameOf(chosen.item.id) }}</p>
          <p>{{ t('inventory.count', { count: chosen.item.count }) }}</p>
          <p v-for="one in chosen.item.enchantments" :key="one.id" class="magic">{{ looks.enchantments[one.id] ?? plain(one.id) }} {{ roman(one.level) }}</p>
          <p v-if="chosen.item.maxDamage">{{ s('players.durability', { left: chosen.item.maxDamage - (chosen.item.damage ?? 0), total: chosen.item.maxDamage }) }}</p>
          <p class="soft small">{{ chosen.item.id }}</p>
        </div>
        <section v-if="chosen.item.contents?.length" class="stack">
          <h3>{{ t('inventory.contents') }}</h3>
          <ul class="list">
            <li v-for="inside in chosen.item.contents" :key="inside.slot" class="item row">
              <img v-if="looks.icons[inside.id]" :src="looks.icons[inside.id]" alt="" class="picture" />
              <span class="grow">{{ inside.count }} × {{ inside.name ?? nameOf(inside.id) }}</span>
            </li>
          </ul>
        </section>
        <button v-if="(link.guest || can('admin'))" type="button" class="button danger wide" :disabled="!connected || taking || link.phase !== 'online'" @click="take">
          <Trash2 :size="20" aria-hidden="true" />{{ s('players.takeAway') }}
        </button>
        <p v-if="(link.guest || can('admin')) && !connected" class="soft small">{{ t('inventory.offline') }}</p>
        <button type="button" class="button wide" @click="chosen = null">{{ t('common.close') }}</button>
      </Sheet>
    </Transition>
  </Sheet>
</template>

<style scoped>
.stats {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(6rem, 1fr));
  gap: 0.5rem;
  margin: 0;
}
.stats > div {
  padding: 0.5rem;
  border-radius: 0.875rem;
  background: var(--raised);
}
.stats dd {
  margin: 0;
  color: var(--strong);
  font-size: 0.9375rem;
  font-weight: 600;
}
.label {
  margin-bottom: 0.5rem;
  font-size: 0.9375rem;
}
/* Nine across, as in the game: it takes some of the margin of the panel. */
.slots {
  display: grid;
  grid-template-columns: repeat(9, minmax(0, 3rem));
  justify-content: center;
  gap: 2px;
  margin: 0 -0.75rem;
}
.bar {
  margin-top: 0.5rem;
}
.off {
  grid-column: 6;
}
.kind {
  color: var(--strong);
}
.magic {
  color: var(--warn);
}
.picture {
  width: 2rem;
  height: 2rem;
  object-fit: contain;
  image-rendering: pixelated;
}
</style>
