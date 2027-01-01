<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue';

import { account as guest, enterWithAccount, signOut as leaveShared } from '../account';
import { confirm, run } from '../feedback';
import { native } from '../here';
import { loadSettingTexts, problem, s, t } from '../i18n';

/** The account of this phone, always with Discord: it keeps the addresses, and giving access takes it. */
interface Overview {
  account: { username: string; discord: string | null } | null;
  discord: boolean;
  device: string;
}
interface Reply {
  codes: string[];
  suggestion: string | null;
  overview: Overview;
}
const emit = defineEmits<{ linked: [yes: boolean] }>();

const overview = ref<Overview | null>(null);
const failed = ref('');
const working = ref(false);
/** Waiting for the person to say yes in the browser. */
const away = ref(false);
/** The username, for whoever has no account yet. */
const naming = ref<string | null>(null);
/** On screen until the person says they are saved. */
const codes = ref<string[]>([]);
const account = computed(() => overview.value?.account ?? null);
// Not before the codes are saved: whoever listens hides this.
watch(() => Boolean(account.value?.discord) && !codes.value.length, (yes) => emit('linked', yes));

function take(next: Overview) {
  overview.value = next;
  // The servers that others share come with it. If that fails, their page says why.
  if (next.account?.discord && !guest.person) void enterWithAccount().catch(() => undefined);
}
async function load() {
  failed.value = '';
  try {
    await loadSettingTexts();
    take(await native<Overview>('public_overview'));
  } catch (error) {
    failed.value = problem(error);
  }
}
onMounted(load);
onUnmounted(() => away.value && void native('public_discord_cancel').catch(() => undefined));

async function discord(request: { kind: 'enter' } | { kind: 'register'; username: string } | { kind: 'link'; password: string }) {
  [working.value, away.value] = [true, request.kind !== 'register'];
  const page = { done: s('discord.pageDone'), refused: s('discord.pageRefused'), back: s('discord.pageBack'), app: t('here.back') };
  await run(async () => {
    const reply = await native<Reply | null>('public_discord', { request, page });
    // Cancelled.
    if (!reply) return;
    codes.value = reply.codes;
    naming.value = reply.suggestion;
    take(reply.overview);
  });
  [working.value, away.value] = [false, false];
}
async function signOut() {
  if (!(await confirm({ title: t('here.signOutTitle'), text: t('here.signOutText'), yes: s('account.signOut'), danger: true }))) return;
  working.value = true;
  await run(async () => {
    if (guest.person) await leaveShared();
    take((await native<Reply>('public_account', { request: { kind: 'unlink', device: overview.value?.device } })).overview);
  });
  working.value = false;
}
const copy = () => run(() => navigator.clipboard.writeText(codes.value.join('\n')), t('common.copied'));
</script>

<template>
  <section v-if="failed" class="card stack">
    <p>{{ failed }}</p>
    <button type="button" class="button" @click="load">{{ t('common.retry') }}</button>
  </section>
  <section v-else-if="codes.length" class="card stack">
    <h2>{{ s('account.codesTitle') }}</h2>
    <p class="soft small">{{ t('here.codes') }}</p>
    <ul class="codes"><li v-for="one in codes" :key="one">{{ one }}</li></ul>
    <button type="button" class="button wide" @click="copy">{{ s('account.copyAll') }}</button>
    <button type="button" class="button main wide" @click="codes = []">{{ s('account.codesSaved') }}</button>
  </section>
  <section v-else-if="away" class="card stack" role="status">
    <h2>{{ s('discord.awayTitle') }}</h2>
    <p class="soft small">{{ s('discord.awayText') }}</p>
    <button type="button" class="button wide" @click="run(() => native('public_discord_cancel'))">{{ t('common.cancel') }}</button>
  </section>
  <form v-else-if="naming !== null && !account" class="card stack" @submit.prevent="discord({ kind: 'register', username: naming.trim() })">
    <h2>{{ s('discord.nameTitle') }}</h2>
    <p class="soft small">{{ s('discord.nameText') }}</p>
    <input v-model="naming" class="field" type="text" maxlength="24" autocomplete="username" autocapitalize="none" spellcheck="false" :aria-label="s('account.username')" />
    <button type="submit" class="button main wide" :disabled="working || !naming.trim()">{{ s('account.create') }}</button>
    <button type="button" class="button wide" @click="naming = null">{{ t('common.cancel') }}</button>
  </form>
  <section v-else-if="account" class="card stack">
    <div class="row">
      <div class="grow">
        <p class="cut">{{ account.username }}</p>
        <p v-if="account.discord" class="soft small cut">Discord · {{ account.discord }}</p>
      </div>
      <button type="button" class="button" :disabled="working" @click="signOut">{{ s('account.signOut') }}</button>
    </div>
    <button v-if="!account.discord" type="button" class="button main wide" :disabled="working" @click="discord({ kind: 'link', password: '' })">{{ s('discord.link') }}</button>
  </section>
  <section v-else-if="overview?.discord" class="card stack">
    <p class="soft small">{{ t('here.account') }}</p>
    <button type="button" class="button main wide" :disabled="working" @click="discord({ kind: 'enter' })">{{ s('discord.continue') }}</button>
  </section>
</template>

<style scoped>
.codes {
  display: grid;
  gap: 0.5rem;
  font-family: ui-monospace, monospace;
  text-align: center;
  user-select: all;
}
</style>
