<script setup lang="ts">
import { CircleAlert, CircleCheck, CloudOff, Info, LoaderCircle, MonitorOff } from 'lucide-vue-next';
import { computed, onMounted, ref, watch } from 'vue';

import { account, finishSignIn, joining, refresh } from './account';
import AddressesSheet from './components/AddressesSheet.vue';
import BothWays from './components/BothWays.vue';
import GuestAsking from './components/GuestAsking.vue';
import Logo from './components/Logo.vue';
import PcsSheet from './components/PcsSheet.vue';
import SettingsSheet from './components/SettingsSheet.vue';
import Sheet from './components/Sheet.vue';
import { question, run, toast, toasts } from './feedback';
import { app, inside, onBack, onOpened } from './here';
import { locale, t } from './i18n';
import { link, onNotice, reconnect } from './link';
import { noticeText } from './notices';
import { checkPush, tellNotices } from './push';
import { openServer, route } from './route';
import HomeView from './views/HomeView.vue';
import PairView from './views/PairView.vue';
import ServerView from './views/ServerView.vue';
import SharedView from './views/SharedView.vue';

/** Opened from the QR with the phone's camera. It leaves the address at once. */
const invite = ref('');
const invites = ref(0);
/** Pairing one more PC, with others already there. */
const adding = ref(false);
function takeInvite(address = location.href) {
  if (!new URL(address).hash.startsWith('#1.')) return;
  invite.value = address;
  invites.value++;
  adding.value = true;
  history.replaceState(history.state, '', location.pathname);
}
/** The servers of other people are on screen. */
const shared = ref(false);
const entering = ref(false);
const refused = ref(false);
/** The invitation link that was opened, and whether it was already accepted before signing in. */
const join = ref<{ secret: string; accepted: boolean } | null>(null);
function takeJoin(address = location.href) {
  const secret = /^#join=([\w-]{43})$/.exec(new URL(address).hash)?.[1];
  if (!secret) return;
  history.replaceState(history.state, '', location.pathname);
  join.value = { secret, accepted: false };
  [shared.value, adding.value] = [true, false];
}
/** Back from Discord, or from the address its owner sends to a guest. */
function takeGuest() {
  const back = /^#(?:ticket=([\w-]+)|(refused)=1|shared)$/.exec(location.hash);
  if (!back) return;
  history.replaceState(history.state, '', location.pathname);
  shared.value = true;
  refused.value = !!back[2];
  if (!back[1]) return;
  entering.value = true;
  void run(async () => {
    await finishSignIn(back[1]!);
    const secret = await joining();
    if (secret) join.value = { secret, accepted: true };
  }).then(() => (entering.value = false));
}
function takeHash() {
  takeInvite();
  takeJoin();
  takeGuest();
}
takeHash();
addEventListener('hashchange', takeHash);
// The same addresses, when it is the app that opens them.
onOpened((address) => {
  if (!address.startsWith('https://app.xero.lol/')) return;
  takeInvite(address);
  takeJoin(address);
  if (address.endsWith('#shared')) shared.value = true;
});
/** Someone who only uses the servers of others never sees how to pair a PC. */
const onShared = computed(() => !adding.value && (shared.value || (link.phase === 'unpaired' && !!account.person)));
watch(
  () => account.opening !== null && !!link.servers?.some((one) => one.id === account.opening),
  (there) => {
    if (there) openServer(account.opening!);
    if (there) account.opening = null;
  },
);

const settings = ref(false);
const addresses = ref(false);
const choosing = ref(false);
function add() {
  choosing.value = false;
  invites.value++;
  adding.value = true;
}
const lookAt = () => account.person && !document.hidden && void refresh().catch(() => undefined);
onMounted(lookAt);
const server = computed(() => link.servers?.find((s) => s.id === route.server));
/** Coming back takes a moment: only what lasts is worth saying. */
const slow = ref(false);
watch(
  () => link.phase === 'connecting',
  (is, _, clean) => {
    slow.value = false;
    if (!is) return;
    const patience = inside.value ? 6000 : 800;
    let timer = 0;
    const wait = () => (timer = window.setTimeout(() => (document.hidden ? wait() : (slow.value = true)), patience));
    wait();
    clean(() => clearTimeout(timer));
  },
  { immediate: true },
);
const trouble = computed(() => (link.phase === 'online' || (link.phase === 'connecting' && !slow.value) ? null : link.phase === 'pcOff' ? 'pcOff' : link.phase === 'noNetwork' ? 'noNetwork' : 'connecting'));
const notes = ref<{ $el: HTMLElement }>();
// Above the open panels too: what is shown last goes on top.
watch(
  () => toasts.value.at(-1)?.id,
  () => {
    notes.value?.$el.togglePopover?.(false);
    notes.value?.$el.togglePopover?.(true);
  },
);
const marks = { good: CircleCheck, bad: CircleAlert, plain: Info };
const icons = { pcOff: MonitorOff, noNetwork: CloudOff, connecting: LoaderCircle };

function answer(yes: boolean) {
  question.value?.resolve(yes);
  question.value = null;
}
onNotice((notice) => toast(notice.kind === 'restarting' ? 'plain' : 'bad', noticeText(notice, locale.value).join('. ')));
if (!app) onMounted(checkPush);
watch(() => link.room + link.phase, () => !inside.value && !link.guest && link.phase === 'online' && void checkPush());
if (app) watch([() => link.pcs, locale], () => void tellNotices().catch(() => undefined));
/** What is over the page and is not a sheet. */
const over = computed(() => (onShared.value ? () => (([shared.value, join.value] = [false, null]), undefined) : adding.value ? () => (adding.value = false) : null));
let leaveOver: (() => void) | undefined;
watch(over, (close) => {
  leaveOver?.();
  leaveOver = close ? onBack(close) : undefined;
});
watch(() => link.removed, (pc) => pc && (link.pcs.length > 0 || account.person) && toast('bad', link.removedGuest ? t('shared.gone') : t('pair.removed', { pc })));
</script>

<template>
  <div v-if="link.phase === 'starting'" class="starting"><Logo :scale="4" /></div>
  <div v-else-if="entering" class="starting" role="status"><Logo :scale="4" /><span class="sr">{{ t('common.loading') }}</span></div>
  <SharedView v-else-if="onShared" v-model:join="join" :refused="refused" @done="shared = false" @back="[shared, join] = [false, null]" />
  <PairView v-else-if="link.phase === 'unpaired' || adding" :key="invites" :invite="invite" @used="invite = ''" @done="adding = false" @shared="[shared, adding] = [true, false]" />
  <component :is="server ? ServerView : HomeView" v-else :key="link.room" :server="server!" @settings="settings = true" @pcs="choosing = true" @shared="shared = true">
    <Transition name="fade">
    <div v-if="trouble" class="trouble" role="status">
      <component :is="icons[trouble]" :size="22" :class="trouble === 'connecting' ? 'spin' : ''" aria-hidden="true" />
      <div class="grow">
        <p class="what">{{ trouble === 'pcOff' && link.guest ? t('guest.pcOff', { name: link.pc }) : t(`trouble.${trouble}`) }}</p>
        <p v-if="trouble !== 'connecting'" class="soft small">{{ t(trouble === 'pcOff' && link.guest ? 'guest.pcOffText' : `trouble.${trouble}Text`) }}</p>
      </div>
      <button v-if="trouble !== 'connecting'" type="button" class="button" @click="reconnect">{{ t('common.retry') }}</button>
    </div>
    </Transition>
  </component>

  <Transition name="sheet" appear><PcsSheet v-if="choosing" @add="add" @shared="[shared, choosing] = [true, false]" @close="choosing = false" /></Transition>
  <GuestAsking v-if="app" />
  <BothWays v-if="app" />
  <Transition name="sheet" appear><SettingsSheet v-if="settings" @addresses="[settings, addresses] = [false, true]" @close="settings = false" /></Transition>
  <Transition name="sheet" appear><AddressesSheet v-if="addresses" @close="addresses = false" /></Transition>
  <Transition name="sheet" appear>
  <Sheet v-if="question" :title="question.title" @close="answer(false)">
    <p>{{ question.text }}</p>
    <div class="row">
      <button type="button" class="button grow" autofocus @click="answer(false)">{{ t('common.cancel') }}</button>
      <button type="button" class="button grow" :class="question.danger ? 'danger' : 'main'" @click="answer(true)">{{ question.yes }}</button>
    </div>
  </Sheet>
  </Transition>
  <TransitionGroup ref="notes" popover="manual" tag="div" name="toast" class="toasts" aria-live="polite">
    <p v-for="one in toasts" :key="one.id" class="toast" :class="one.kind"><component :is="marks[one.kind]" :size="20" class="mark" aria-hidden="true" /><span>{{ one.text }}</span></p>
  </TransitionGroup>
</template>

<style scoped>
.starting {
  height: 100%;
  display: grid;
  place-items: center;
}
.starting svg {
  animation: breathe 1.8s ease-in-out infinite;
}
@keyframes breathe {
  50% {
    opacity: 0.55;
    transform: translateY(-4px);
  }
}
.trouble {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.75rem;
  width: calc(100% - 2rem);
  max-width: 38rem;
  margin: 0 auto 0.75rem;
  padding: 0.75rem 1rem;
  border-radius: 1.25rem;
  background: var(--card);
  border: 1px solid var(--line);
}
.trouble .button {
  width: 100%;
}
main .trouble {
  width: 100%;
  margin: 0;
}
.what {
  color: var(--strong);
  font-weight: 500;
}
.toasts {
  position: fixed;
  z-index: 10;
  inset: calc(0.75rem + var(--safe-top)) 1rem auto;
  /* Nothing of the look a popover brings. */
  width: auto;
  height: auto;
  margin: 0;
  padding: 0;
  border: 0;
  background: none;
  color: inherit;
  overflow: visible;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 0.5rem;
  pointer-events: none;
}
.toast {
  display: flex;
  gap: 0.625rem;
  max-width: 36rem;
  padding: 0.75rem 1rem;
  border-radius: 1.25rem;
  background: var(--raised);
  border: 1px solid var(--line);
  color: var(--strong);
  box-shadow: var(--shade);
  overflow-wrap: anywhere;
}
.toast.bad {
  background: var(--bad-back);
}
.good .mark {
  color: var(--good);
}
.bad .mark {
  color: var(--bad);
}
.plain .mark {
  color: var(--brand);
}
.toast-enter-active,
.toast-move {
  transition: transform 0.45s var(--spring), opacity 0.2s;
}
.toast-leave-active {
  position: absolute;
  transition: transform 0.22s ease-in, opacity 0.2s;
}
.toast-enter-from,
.toast-leave-to {
  opacity: 0;
  transform: translateY(-120%) scale(0.92);
}
</style>
