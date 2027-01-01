<script setup lang="ts">
import { ChevronRight, Copy, Link2, UserPlus } from 'lucide-vue-next';
import { computed, onMounted, onUnmounted, ref } from 'vue';

import { profileOf } from '../../../../desktop-frontend/src/access';
import AccountCard from '../../components/AccountCard.vue';
import { run } from '../../feedback';
import { bridge, native } from '../../here';
import { comma, formatDate, problem, s, t } from '../../i18n';
import type { Permission, Server } from '../../link';
import type { Guest, GuestLink, Guests } from './access';
import AccessSheet from './AccessSheet.vue';
import LinkSheet from './LinkSheet.vue';
import Waiting from './Waiting.vue';

/** The people who may use this server of the phone, each with their own Discord account. */
const props = defineProps<{ server: Server }>();
const PANEL = 'https://app.xero.lol/#shared';

const data = ref<Guests | null>(null);
const failed = ref('');
/** Whether the account has a Discord, which inviting takes. */
const linked = ref(false);
const editing = ref<{ guest: Guest | null } | null>(null);
const shown = ref<GuestLink | null>(null);
const people = computed(() => data.value?.people ?? []);

/** What our servers said last is not lost by looking only at this phone. */
function show(next: Guests) {
  const before = new Map(people.value.map((one) => [one.person, one.state]));
  for (const one of next.people) one.state ??= before.get(one.person) ?? null;
  data.value = next;
}
async function load(sync = true) {
  try {
    show(await native<Guests>('guests_overview', { server: props.server.id, sync }));
    failed.value = '';
  } catch (error) {
    if (!data.value) failed.value = problem(error);
  }
}
const isOver = (one: Guest) => one.until !== null && one.until * 1000 <= Date.now();
function status(one: Guest) {
  if (one.until && isOver(one)) return s('access.over', { date: formatDate(one.until * 1000) });
  if (one.connected) return s('phones.connected');
  if (one.state === 'declined') return s('access.declined');
  if (one.state === 'pending') return s('access.pending');
  const seen = Math.max(0, ...one.devices.map((device) => device.lastSeen ?? 0));
  return seen ? s('phones.seen', { date: formatDate(seen * 1000) }) : s('phones.never');
}
const rights = (one: { may: Permission[] }) => [s(`access.profile.${profileOf(one.may)}`), one.may.map((what) => s(`access.may.${what}`)).join(comma.value)].filter(Boolean).join(' · ');
const copy = (text: string) => navigator.clipboard.writeText(text);
function saved(next: Guests) {
  show(next);
  editing.value = shown.value = null;
}
/** A new link opens at once: what is left is sending it. */
function linkMade(next: Guests) {
  saved(next);
  shown.value = next.links.at(-1) ?? null;
}

let stop: (() => void) | undefined;
let gone = false;
/** Whoever was invited may answer at any moment. */
const poll = setInterval(() => !document.hidden && people.value.some((one) => one.state === 'pending') && void load(), 15_000);
onMounted(async () => {
  void load();
  const off = await bridge?.event.listen('remote-changed', () => void load(false));
  if (gone) off?.();
  else stop = off;
});
onUnmounted(() => {
  gone = true;
  clearInterval(poll);
  stop?.();
});
</script>

<template>
  <div class="stack">
    <p class="soft">{{ s('access.text') }}</p>
    <Waiting v-if="!data" :failed="failed" @retry="load()" />
    <template v-else>
      <p v-if="data.error" class="card warn">{{ problem(data.error) }}</p>
      <p v-if="!linked" class="soft small">{{ s('access.needsDiscord') }}</p>
      <AccountCard v-show="!linked" @linked="linked = $event" />
      <button v-if="linked" type="button" class="button main wide" @click="editing = { guest: null }"><UserPlus :size="20" aria-hidden="true" />{{ s('access.add') }}</button>
      <ul v-if="data.links.length" class="list" :aria-label="s('access.linkUnused')">
        <li v-for="one in data.links" :key="one.id">
          <button type="button" class="item row" @click="shown = one">
            <Link2 :size="20" class="soft" aria-hidden="true" />
            <span class="grow">
              <span class="name">{{ s('access.linkUnused') }}</span>
              <span class="soft small line">{{ s('access.linkExpires', { date: formatDate(one.expires * 1000) }) }}</span>
              <span class="small line">{{ rights(one) }}</span>
            </span>
            <ChevronRight :size="18" class="soft flip" aria-hidden="true" />
          </button>
        </li>
      </ul>
      <ul v-if="people.length" class="list">
        <li v-for="one in people" :key="one.person">
          <button type="button" class="item row" @click="editing = { guest: one }">
            <span class="grow">
              <span class="name cut" dir="auto">{{ one.name ?? one.person }}</span>
              <span class="soft small line">{{ status(one) }}<template v-if="one.until && !isOver(one)"> · {{ s('access.ends', { date: formatDate(one.until * 1000) }) }}</template></span>
              <span class="small line">{{ rights(one) }}</span>
            </span>
            <ChevronRight :size="18" class="soft flip" aria-hidden="true" />
          </button>
        </li>
      </ul>
      <p v-else-if="linked && !data.links.length" class="card soft">{{ s('access.nobody') }}</p>
      <section v-if="people.some((one) => one.state === 'pending')" class="card stack">
        <h2>{{ s('access.howTitle') }}</h2>
        <p class="soft small">{{ s('access.howText') }}</p>
        <button type="button" class="button wide" @click="run(() => copy(PANEL), t('common.copied'))"><Copy :size="20" aria-hidden="true" />app.xero.lol/#shared</button>
      </section>
      <section v-if="data.log.length" class="card stack">
        <h2>{{ s('access.log') }}</h2>
        <ul class="log small">
          <li v-for="(deed, i) in data.log.slice(0, 30)" :key="`${deed.at}-${i}`">
            <span class="soft">{{ formatDate(deed.at * 1000) }}</span><br />{{ deed.name }} · {{ s(`phones.deed.${deed.action}`) }}<template v-if="deed.detail"> · {{ deed.detail }}</template><span v-if="!deed.ok" class="bad"> · {{ s('phones.failed') }}</span>
          </li>
        </ul>
      </section>
    </template>
    <Transition name="sheet" appear>
      <AccessSheet v-if="editing" :server="server.id" :guest="editing.guest" :known="people.map((one) => one.person)" @saved="saved" @linked="linkMade" @changed="load(false)" @close="editing = null" />
    </Transition>
    <Transition name="sheet" appear>
      <LinkSheet v-if="shown" :server="server.id" :link="shown" @saved="saved" @close="shown = null" />
    </Transition>
  </div>
</template>

<style scoped>
.name {
  display: block;
  color: var(--strong);
  font-weight: 500;
}
.line {
  display: block;
}
.warn {
  color: var(--warn);
}
.bad {
  color: var(--bad);
}
.log {
  display: grid;
  gap: 0.75rem;
  overflow-wrap: anywhere;
}
</style>
