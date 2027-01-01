<script setup lang="ts">
import { Copy } from 'lucide-vue-next';
import { computed, onMounted, onUnmounted, ref } from 'vue';

import { confirm, run } from '../../feedback';
import { native } from '../../here';
import { problem, s, t } from '../../i18n';
import type { Server } from '../../link';
import Waiting from './Waiting.vue';

/** The address under xero.lol of a server of this phone, for friends to join. */
const props = defineProps<{ server: Server }>();
interface Status {
  name: string | null;
  online: boolean;
  error: string | null;
  /** The ones other servers of this phone have. */
  used: string[];
}
interface Region {
  id: string;
  city: string;
}
const DOMAIN = 'xero.lol';

const status = ref<Status | null>(null);
const regions = ref<Region[]>([]);
/** Every address of the account. */
interface Name {
  name: string;
  holder?: { here: boolean; device: string; server: string } | null;
}
const names = ref<Name[]>([]);
const away = (address: string) => {
  const holder = names.value.find((one) => one.name === address)?.holder;
  return holder && !holder.here ? holder : undefined;
};
/** What is in use on another device stops there. */
async function accepted(address: string) {
  const there = away(address);
  if (!there) return true;
  return confirm({ title: s('addresses.changeTitle'), text: s('addresses.willMove', { address: `${address}.${DOMAIN}`, server: there.server, device: there.device }), yes: s('addresses.change') });
}
const free = computed(() => names.value.map((one) => one.name).filter((one) => one !== status.value?.name && !status.value?.used.includes(one)));
const pings = ref<[string, number][]>([]);
const failed = ref('');
const name = ref('');
const region = ref('');
const changing = ref(false);
const working = ref(false);

const look = async () => void (status.value = await native<Status>('public_status', { serverId: props.server.id }));
async function load() {
  failed.value = '';
  try {
    await look();
    const all = await native<{ regions: Region[]; names: Name[] }>('public_overview');
    regions.value = all.regions;
    names.value = all.names;
    if (all.regions.length > 1) pings.value = await native('public_measure', { regions: all.regions });
  } catch (error) {
    failed.value = problem(error);
  }
}
const nearest = computed(() => pings.value[0]?.[0] ?? regions.value[0]?.id ?? '');
const nearestCity = computed(() => regions.value.find((one) => one.id === nearest.value)?.city ?? '');
const live = computed(() => {
  if (!props.server.running) return s('public.sleeping');
  if (status.value?.online) return s('public.online');
  return status.value?.error ? `${s('public.connecting')} ${problem(status.value.error)}` : s('public.connecting');
});

async function publish() {
  const wanted = name.value.trim();
  if (!wanted || working.value || !nearest.value || !(await accepted(wanted.toLowerCase()))) return;
  working.value = true;
  const done = await run(() => native('public_claim', { serverId: props.server.id, name: wanted, region: region.value || nearest.value }), s('public.published'));
  if (done) [changing.value, name.value] = [false, ''];
  if (done) await load();
  working.value = false;
}
async function use(free: string) {
  if (!(await accepted(free))) return;
  working.value = true;
  if (await run(() => native('public_assign', { name: free, serverId: props.server.id }), s('public.published'))) changing.value = false;
  await load();
  working.value = false;
}
async function release() {
  if (!(await confirm({ title: s('public.removeTitle'), text: s('public.removeText'), yes: s('friends.disable'), danger: true }))) return;
  working.value = true;
  await run(() => native('public_release', { serverId: props.server.id }));
  await load();
  working.value = false;
}
const copy = (text: string) => run(() => navigator.clipboard.writeText(text), t('common.copied'));

let timer: ReturnType<typeof setInterval> | undefined;
onMounted(() => {
  void load();
  timer = setInterval(() => !document.hidden && status.value?.name && void look().catch(() => undefined), 3000);
});
onUnmounted(() => clearInterval(timer));
</script>

<template>
  <div class="stack">
    <p class="soft">{{ s('public.text') }}</p>
    <Waiting v-if="!status || failed" :failed="failed" @retry="load" />
    <section v-else-if="status.name && !changing" class="card stack">
      <button type="button" class="row address" @click="copy(`${status.name}.${DOMAIN}`)">
        <bdi class="grow cut">{{ status.name }}.{{ DOMAIN }}</bdi>
        <Copy :size="20" class="soft" :aria-label="t('common.copy')" />
      </button>
      <p class="row small soft" aria-live="polite"><span class="dot" :class="status.online ? 'on' : ''" /> <span class="grow">{{ live }}</span></p>
      <button type="button" class="button wide" :disabled="working" @click="changing = true">{{ s('public.change') }}</button>
      <button type="button" class="button danger wide" :disabled="working" @click="release">{{ s('friends.disable') }}</button>
    </section>
    <section v-if="status && !failed && (!status.name || changing) && free.length" class="card stack">
      <h2>{{ s('public.free') }}</h2>
      <button v-for="one in free" :key="one" type="button" class="button wide" :disabled="working" @click="use(one)">
        <span class="choice"><bdi>{{ one }}.{{ DOMAIN }}</bdi><span v-if="away(one)" class="soft small" dir="auto">{{ s('addresses.elsewhere', { device: away(one)!.device, server: away(one)!.server }) }}</span></span>
      </button>
    </section>
    <form v-if="status && !failed && (!status.name || changing)" class="card stack" @submit.prevent="publish">
      <div>
        <label for="address" class="label">{{ s('public.name') }}</label>
        <div class="row" dir="ltr">
          <input id="address" v-model="name" class="field" type="text" maxlength="32" autocomplete="off" autocapitalize="none" autocorrect="off" spellcheck="false" :placeholder="s('public.example')" />
          <span class="soft domain">.{{ DOMAIN }}</span>
        </div>
      </div>
      <div v-if="regions.length > 1">
        <label for="region" class="label">{{ s('public.region') }}</label>
        <select id="region" v-model="region" class="field">
          <option value="">{{ s('public.nearest', { city: nearestCity }) }}</option>
          <option v-for="one in regions" :key="one.id" :value="one.id">{{ one.city }}</option>
        </select>
      </div>
      <button type="submit" class="button main wide" :disabled="working || !name.trim() || !nearest">{{ s('public.publish') }}</button>
      <button v-if="changing" type="button" class="button wide" @click="changing = false">{{ t('common.cancel') }}</button>
    </form>
    <p class="soft small">{{ t('here.safe') }}</p>
  </div>
</template>

<style scoped>
.domain {
  white-space: nowrap;
}
.address {
  width: 100%;
  color: var(--strong);
  font-weight: 600;
  text-align: start;
}
.choice {
  display: grid;
}
.label {
  display: block;
  margin-bottom: 0.5rem;
  color: var(--strong);
  font-weight: 500;
}
</style>
