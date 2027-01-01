<script setup lang="ts">
import { ArrowLeft, Check, Copy, LoaderCircle, LogOut, RefreshCw } from 'lucide-vue-next';
import { computed, onMounted, onUnmounted, ref, watch } from 'vue';

import { account, answer, enterWithAccount, offer, open, refresh, signIn, signOut, takeLink, whyNot, type Invitation, type Offer } from '../account';
import AccountCard from '../components/AccountCard.vue';
import Logo from '../components/Logo.vue';
import Scene from '../components/Scene.vue';
import { thisDevice } from '../device';
import { confirm, run, toast } from '../feedback';
import { app } from '../here';
import { comma, formatDate, loadSettingTexts, locale, problem, sOptional, t } from '../i18n';
import { link } from '../link';
import { buzz } from '../motion';

/** The servers of other people: the invitations, and the ones already accepted. */
const props = defineProps<{ refused: boolean }>();
const emit = defineEmits<{ done: []; back: [] }>();
/** The invitation link that was opened, if that is how they came. */
const join = defineModel<{ secret: string; accepted: boolean } | null>('join', { required: true });

const working = ref('');
const failed = ref(props.refused ? t('shared.refused') : '');
const waiting = ref<{ name: string; number: string } | null>(null);
const invites = computed(() => account.invitations?.filter((one) => !one.accepted) ?? []);
const accepted = computed(() => account.invitations?.filter((one) => one.accepted) ?? []);

async function load() {
  if (!account.person) return;
  failed.value = '';
  try {
    await refresh();
  } catch (error) {
    failed.value = problem(error);
  }
}
// The names of the permissions are written once, with the desktop app.
watch(locale, () => void run(loadSettingTexts), { immediate: true });
const again = () => document.hidden || waiting.value || void load();
onMounted(() => {
  void load();
  document.addEventListener('visibilitychange', again);
});
let stop: AbortController | undefined;
onUnmounted(() => {
  document.removeEventListener('visibilitychange', again);
  stop?.abort();
});

async function doing(what: string, work: () => Promise<unknown>) {
  working.value = what;
  await run(work);
  working.value = '';
}
async function enter(one: Invitation) {
  stop = new AbortController();
  const { signal } = stop;
  working.value = one.id;
  try {
    await open(one, thisDevice(), (number) => (waiting.value = { name: one.host, number }), signal);
    buzz(14);
    emit('done');
  } catch (error) {
    if (!signal.aborted) toast('bad', whyNot(error, one.host));
  }
  waiting.value = null;
  working.value = '';
}
async function accept(one: Invitation) {
  await doing(one.id, () => answer(one, true));
  const now = account.invitations?.find((other) => other.id === one.id);
  if (now?.accepted) await enter(now);
}
const decline = (one: Invitation) => doing(one.id, () => answer(one, false));
async function leave(one: Invitation) {
  if (await confirm({ title: t('shared.leaveTitle', { name: one.name }), text: t('shared.leaveText'), yes: t('shared.leave'), danger: true })) await decline(one);
}
async function out() {
  if (await confirm({ title: t('shared.signOut'), text: t('shared.signOutText'), yes: t('shared.signOut'), danger: true })) await doing('out', signOut);
}

async function linked(yes: boolean) {
  failed.value = '';
  if (!yes || account.person) return;
  try {
    await enterWithAccount();
  } catch (error) {
    failed.value = problem(error);
  }
}

const offered = ref<Offer | null>(null);
const noOffer = ref('');
async function look() {
  const secret = join.value?.secret;
  [offered.value, noOffer.value] = [null, ''];
  if (!secret) return;
  try {
    const found = await offer(secret);
    if (join.value?.secret === secret) offered.value = found;
  } catch (error) {
    if (join.value?.secret === secret) noOffer.value = problem(error);
  }
}
async function joinIn() {
  const secret = join.value?.secret;
  if (!secret) return;
  // Accepting is going to Discord and coming back: then it goes on by itself.
  if (!account.person) return doing('join', () => signIn(secret));
  let taken: Invitation | undefined;
  await doing('join', async () => (taken = await takeLink(secret)));
  // Not even seen when it was accepted before signing in.
  if (!taken) return offered.value ? undefined : look();
  join.value = null;
  await enter(taken);
}
watch(() => join.value?.secret, () => (join.value?.accepted ? void joinIn() : void look()), { immediate: true });

const may = (one: Offer) => (one.may.length ? one.may.map((what) => sOptional(`access.may.${what}`)).filter(Boolean).join(comma.value) : t('shared.onlyLook'));
const copied = ref(false);
async function copyId() {
  if (!(await run(() => navigator.clipboard.writeText(account.person)))) return;
  copied.value = true;
  setTimeout(() => (copied.value = false), 1800);
}
</script>

<template>
  <main class="page shared">
    <header class="top row">
      <button v-if="app || link.pcs.length || !account.person" type="button" class="icon" :aria-label="t('common.back')" @click="emit('back')"><ArrowLeft class="flip" :size="22" aria-hidden="true" /></button>
      <Logo :scale="2" />
    </header>

    <section v-if="waiting" class="stack big" aria-live="polite">
      <h1>{{ t('shared.waitTitle', { name: waiting.name }) }}</h1>
      <p class="soft">{{ t('shared.waitText', { name: waiting.name }) }}</p>
      <p class="number">{{ waiting.number }}</p>
      <p class="row soft"><LoaderCircle class="spin" :size="22" aria-hidden="true" /> {{ t('shared.waiting') }}</p>
      <button type="button" class="button wide" @click="stop?.abort()">{{ t('common.cancel') }}</button>
    </section>

    <section v-else-if="join" class="stack big arrive">
      <template v-if="noOffer">
        <h1>{{ t('shared.title') }}</h1>
        <p class="card" role="alert">{{ noOffer }}</p>
        <button type="button" class="button wide" @click="look"><RefreshCw :size="20" aria-hidden="true" />{{ t('common.retry') }}</button>
        <button type="button" class="button wide" @click="join = null">{{ t('common.close') }}</button>
      </template>
      <template v-else-if="!offered">
        <span class="sr" role="status">{{ t('common.loading') }}</span>
        <div class="ghost" style="height: 16rem" />
      </template>
      <template v-else>
        <h1>{{ t('shared.invites', { name: offered.host }) }}</h1>
        <article class="shares">
          <div class="scene" aria-hidden="true"><Scene :of="offered.kind" alive /></div>
          <div class="stack inside">
            <div>
              <h2 class="cut" dir="auto">{{ offered.name }}</h2>
              <p class="soft small">{{ offered.kind }}</p>
            </div>
            <p class="small">{{ t('shared.may') }} {{ may(offered) }}</p>
            <p v-if="offered.until" class="soft small">{{ t('shared.until', { date: formatDate(offered.until * 1000) }) }}</p>
          </div>
        </article>
        <p v-if="failed" class="card" role="alert">{{ failed }}</p>
        <AccountCard v-if="app && !account.person" @linked="linked" />
        <button v-else type="button" class="button main wide" :disabled="working !== ''" @click="joinIn">
          <LoaderCircle v-if="working" class="spin" :size="20" aria-hidden="true" />{{ t(account.person ? 'shared.accept' : 'shared.acceptDiscord') }}
        </button>
        <button type="button" class="button wide" :disabled="working !== ''" @click="join = null">{{ t('shared.notNow') }}</button>
      </template>
    </section>

    <section v-else-if="!account.person" class="stack big arrive">
      <div class="stack">
        <h1>{{ t('shared.title') }}</h1>
        <p class="soft">{{ t('shared.text') }}</p>
      </div>
      <p v-if="failed" class="card" role="alert">{{ failed }}</p>
      <AccountCard v-if="app" @linked="linked" />
      <button v-else type="button" class="button main wide" :disabled="working !== ''" @click="doing('in', () => signIn())">
        <LoaderCircle v-if="working === 'in'" class="spin" :size="20" aria-hidden="true" />{{ t('shared.signIn') }}
      </button>
    </section>

    <div v-else class="stack big arrive">
      <h1>{{ t('shared.title') }}</h1>
      <div v-if="failed" class="card stack" role="alert">
        <p>{{ failed }}</p>
        <button type="button" class="button" @click="load"><RefreshCw :size="20" aria-hidden="true" />{{ t('common.retry') }}</button>
      </div>
      <template v-else-if="!account.invitations">
        <span class="sr" role="status">{{ t('common.loading') }}</span>
        <div v-for="n in 2" :key="n" class="ghost" style="height: 11rem" />
      </template>
      <template v-else>
        <section v-if="invites.length" class="stack">
          <h2>{{ t('shared.new', { count: invites.length }) }}</h2>
          <article v-for="one in invites" :key="one.id" class="shares">
            <div class="scene" aria-hidden="true"><Scene :of="one.kind" alive /></div>
            <div class="stack inside">
              <div>
                <h3 class="cut" dir="auto">{{ one.name }}</h3>
                <p class="soft small">{{ t('shared.from', { name: one.host }) }} · {{ one.kind }}</p>
              </div>
              <p class="small">{{ t('shared.may') }} {{ may(one) }}</p>
              <p v-if="one.until" class="soft small">{{ t('shared.until', { date: formatDate(one.until * 1000) }) }}</p>
              <div class="row">
                <button type="button" class="button grow" :disabled="working !== ''" @click="decline(one)">{{ t('shared.decline') }}</button>
                <button type="button" class="button main grow" :disabled="working !== ''" @click="accept(one)">
                  <LoaderCircle v-if="working === one.id" class="spin" :size="20" aria-hidden="true" />{{ t('shared.accept') }}
                </button>
              </div>
            </div>
          </article>
        </section>
        <section v-if="accepted.length" class="stack">
          <h2 v-if="invites.length">{{ t('shared.yours') }}</h2>
          <article v-for="one in accepted" :key="one.id" class="shares">
            <div class="scene" aria-hidden="true"><Scene :of="one.kind" /></div>
            <div class="row inside">
              <div class="grow">
                <h3 class="cut" dir="auto">{{ one.name }}</h3>
                <p class="soft small">{{ t('shared.from', { name: one.host }) }}</p>
                <p v-if="one.until" class="soft small">{{ t('shared.until', { date: formatDate(one.until * 1000) }) }}</p>
              </div>
              <button type="button" class="icon" :disabled="working !== ''" :aria-label="`${t('shared.leave')}: ${one.name}`" @click="leave(one)"><LogOut class="flip" :size="20" aria-hidden="true" /></button>
              <button type="button" class="button main" :disabled="working !== ''" :aria-label="`${t('shared.open')}: ${one.name}`" @click="enter(one)">
                <LoaderCircle v-if="working === one.id" class="spin" :size="20" aria-hidden="true" />{{ t('shared.open') }}
              </button>
            </div>
          </article>
        </section>
        <p v-if="!account.invitations.length" class="card soft">{{ t('shared.empty') }}</p>
      </template>

      <ul class="list">
        <li>
          <button type="button" class="item row" @click="copyId">
            <span class="grow"><span class="soft small">{{ t('shared.id') }}</span><br /><bdi>{{ account.person }}</bdi></span>
            <component :is="copied ? Check : Copy" :size="20" class="soft" :aria-label="t(copied ? 'common.copied' : 'common.copy')" />
          </button>
        </li>
        <li v-if="!app" class="item row">
          <span class="grow cut">{{ t('shared.signedAs', { name: account.name }) }}</span>
          <button type="button" class="button" :disabled="working !== ''" @click="out">{{ t('shared.signOut') }}</button>
        </li>
      </ul>
    </div>
  </main>
</template>

<style scoped>
.shared {
  padding-top: calc(0.5rem + var(--safe-top));
}
.top {
  min-height: 3rem;
  margin-bottom: 1rem;
}
.big {
  gap: 1.25rem;
}
.shares {
  border: 1px solid var(--line);
  border-radius: 1.5rem;
  background: var(--card);
  overflow: hidden;
}
.scene {
  height: 5.5rem;
}
.inside {
  padding: 0.875rem 1rem 1rem;
}
.number {
  font-size: 3rem;
  font-weight: 600;
  line-height: 1.2;
  font-variant-numeric: tabular-nums;
  color: var(--strong);
}
</style>
