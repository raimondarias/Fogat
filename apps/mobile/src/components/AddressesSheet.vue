<script setup lang="ts">
import { Copy, Trash2 } from 'lucide-vue-next';
import { computed, onMounted, ref } from 'vue';

import { confirm, run } from '../feedback';
import { native } from '../here';
import { loadSettingTexts, problem, s, t } from '../i18n';
import type { Server } from '../link';
import Waiting from '../views/manage/Waiting.vue';
import Sheet from './Sheet.vue';

/** Every address under xero.lol of this account, and the server of this phone each one leads to. */
interface Region {
  id: string;
  city: string;
}
interface Overview {
  names: { name: string; region: string; holder?: { here: boolean; device: string; server: string } | null }[];
  regions: Region[];
  limit: number;
  account: object | null;
}
const emit = defineEmits<{ close: [] }>();
const DOMAIN = 'xero.lol';
const host = (name: string) => `${name}.${DOMAIN}`;

const ready = ref(false);
const overview = ref<Overview | null>(null);
/** Which server has each one. */
const holders = ref<Record<string, number>>({});
const servers = ref<Server[]>([]);
const pings = ref<[string, number][]>([]);
const failed = ref('');
const working = ref(false);
const name = ref('');
const region = ref('');
const target = ref('');
const full = computed(() => !!overview.value && overview.value.names.length >= overview.value.limit);
const cityOf = (id: string) => overview.value?.regions.find((one) => one.id === id)?.city ?? '';
const nearest = computed(() => pings.value[0]?.[0] ?? overview.value?.regions[0]?.id ?? '');
const serverOf = (id: number | undefined) => servers.value.find((one) => one.id === id);

/** Where it is in use, if that is another device of the account. */
const away = (address: string) => {
  const holder = overview.value?.names.find((one) => one.name === address)?.holder;
  return holder && !holder.here ? holder : undefined;
};

async function load() {
  failed.value = '';
  try {
    await loadSettingTexts();
    ready.value = true;
    const [all, names, list] = await Promise.all([
      native<Overview>('public_overview'),
      native<Record<string, number>>('public_names'),
      // The PC on screen may be another one: these are always the ones of this phone.
      native<Server[]>('here_ask', { request: { do: 'servers' } }),
    ]);
    [overview.value, holders.value, servers.value] = [all, names, list];
    if (all.regions.length > 1 && !pings.value.length) pings.value = await native('public_measure', { regions: all.regions });
  } catch (error) {
    if (!overview.value) failed.value = problem(error);
  }
}
onMounted(load);

/** Asks first when it takes something from anyone. */
async function accepted(address: string, to: number | null): Promise<boolean> {
  const effects: string[] = [];
  const previous = to === null ? undefined : overview.value?.names.find((one) => one.name !== address && holders.value[one.name] === to)?.name;
  if (previous) effects.push(s('addresses.willFree', { server: serverOf(to!)?.name ?? '', address: host(previous) }));
  if (previous && serverOf(to!)?.running) effects.push(s('addresses.willDisconnect', { address: host(previous) }));
  const owner = holders.value[address];
  if (owner !== to && serverOf(owner)?.running) effects.push(s('addresses.willDisconnect', { address: host(address) }));
  const there = away(address);
  if (there && to !== null) effects.push(s('addresses.willMove', { address: host(address), server: there.server, device: there.device }));
  return !effects.length || confirm({ title: s('addresses.changeTitle'), text: effects.join(' '), yes: s('addresses.change') });
}
async function assign(address: string, field: HTMLSelectElement) {
  const to = field.value ? Number(field.value) : null;
  working.value = true;
  if (await accepted(address, to)) {
    await run(() => native('public_assign', { name: address, serverId: to }), s('addresses.saved'));
    await load();
  }
  // If it was not done, the list says what there is.
  field.value = String(serverOf(holders.value[address])?.id ?? '');
  working.value = false;
}
async function remove(address: string) {
  if (!(await confirm({ title: s('addresses.removeTitle', { address: host(address) }), text: s('addresses.removeText'), yes: s('addresses.remove'), danger: true }))) return;
  working.value = true;
  await run(() => native('public_delete', { name: address }), s('addresses.removed', { address: host(address) }));
  await load();
  working.value = false;
}
async function create() {
  const wanted = name.value.trim();
  const to = target.value ? Number(target.value) : null;
  if (!wanted || !nearest.value || !(await accepted(wanted, to))) return;
  working.value = true;
  let made = '';
  if (await run(async () => void (made = await native<string>('public_create', { name: wanted, region: region.value || nearest.value })))) {
    [name.value, target.value] = ['', ''];
    // If this fails the address stays in the list, free.
    await run(async () => {
      if (to !== null) await native('public_assign', { name: made, serverId: to });
    }, s('addresses.created', { address: host(made) }));
  }
  await load();
  working.value = false;
}
const copy = (text: string) => run(() => navigator.clipboard.writeText(text), t('common.copied'));
</script>

<template>
  <Sheet :title="t('here.addresses')" tall @close="emit('close')">
    <Waiting v-if="!overview" :failed="failed" @retry="load" />
    <template v-else-if="ready">
      <p class="soft">{{ s('addresses.text') }}</p>
      <p v-if="!overview.names.length" class="card soft">{{ s('addresses.empty') }}</p>
      <ul v-else class="stack">
        <li v-for="one in overview.names" :key="one.name" class="card stack">
          <div class="row">
            <button type="button" class="grow address" @click="copy(host(one.name))">
              <span class="row"><bdi class="cut">{{ host(one.name) }}</bdi><Copy :size="16" class="soft" :aria-label="t('common.copy')" /></span>
              <span class="soft small">{{ cityOf(one.region) }}</span>
              <span v-if="away(one.name)" class="there small" dir="auto">{{ s('addresses.elsewhere', { device: away(one.name)!.device, server: away(one.name)!.server }) }}</span>
            </button>
            <button type="button" class="icon" :disabled="working" :aria-label="`${s('addresses.remove')}: ${host(one.name)}`" @click="remove(one.name)"><Trash2 :size="20" aria-hidden="true" /></button>
          </div>
          <select class="field" :value="serverOf(holders[one.name])?.id ?? ''" :disabled="working" :aria-label="`${s('addresses.server')}: ${host(one.name)}`" @change="assign(one.name, $event.target as HTMLSelectElement)">
            <option value="">{{ s('addresses.server') }}: {{ s('addresses.none') }}</option>
            <option v-for="server in servers" :key="server.id" :value="server.id">{{ server.name }}</option>
          </select>
        </li>
      </ul>
      <p v-if="!overview.account && overview.names.length" class="soft small">{{ t('here.keep') }}</p>
      <form class="card stack" @submit.prevent="create">
        <h2>{{ s('addresses.new') }}</h2>
        <p class="soft small">{{ s('public.count', { used: overview.names.length, limit: overview.limit }) }}</p>
        <p v-if="!overview.account" class="soft small">{{ s('addresses.more') }}</p>
        <template v-if="!full">
          <div class="row" dir="ltr">
            <input v-model="name" class="field" type="text" maxlength="24" autocomplete="off" autocapitalize="none" autocorrect="off" spellcheck="false" :placeholder="s('public.example')" :aria-label="s('public.name')" />
            <span class="soft domain">.{{ DOMAIN }}</span>
          </div>
          <select v-if="overview.regions.length > 1" v-model="region" class="field" :aria-label="s('public.region')">
            <option value="">{{ s('public.nearest', { city: cityOf(nearest) }) }}</option>
            <option v-for="one in overview.regions" :key="one.id" :value="one.id">{{ one.city }}</option>
          </select>
          <select v-if="servers.length" v-model="target" class="field" :aria-label="s('addresses.serverOptional')">
            <option value="">{{ s('addresses.serverOptional') }}</option>
            <option v-for="server in servers" :key="server.id" :value="String(server.id)">{{ server.name }}</option>
          </select>
          <button type="submit" class="button main wide" :disabled="working || !name.trim() || !nearest">{{ s('addresses.create') }}</button>
        </template>
      </form>
    </template>
  </Sheet>
</template>

<style scoped>
.domain {
  white-space: nowrap;
}
.address {
  color: var(--strong);
  font-weight: 600;
  text-align: start;
}
.there {
  display: block;
  color: var(--warn);
  font-weight: 400;
}
.address .row {
  gap: 0.5rem;
}
</style>
