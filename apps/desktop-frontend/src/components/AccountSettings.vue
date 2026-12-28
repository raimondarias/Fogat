<script setup lang="ts">
import { CopyIcon, FileTextIcon, LockOpenIcon, LogInIcon, PlusIcon, ServerIcon } from '@orbiont/assets';
import { computed, onMounted, onUnmounted, ref, watch } from 'vue';

import * as api from '../api';
import { confirm, toast } from '../composables/feedback';
import { privateValue } from '../composables/privacy';
import { copyText, run } from '../composables/servers';
import { formatLocale, t } from '../i18n';
import DiscordButton from './DiscordButton.vue';
import Notice from './Notice.vue';
import TabBar from './TabBar.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

/** The optional account that keeps the addresses when a PC is lost. No email. */
type Way = 'register' | 'login' | 'recover' | 'ask';
type Change = 'password' | 'codes' | 'delete' | 'link' | 'unlink';

const overview = ref<api.PublicOverview | null>(null);
const error = ref('');
const working = ref(false);
const tab = ref<'register' | 'login' | 'recover'>('register');
const way = computed<Way>(() => (tab.value === 'recover' ? help.value : tab.value));
const help = ref<'recover' | 'ask'>('recover');
const username = ref('');
const password = ref('');
const repeat = ref('');
const code = ref('');
const number = ref<string | null>(null);
/** Recovery codes, on screen until the person says they are saved. */
const codes = ref<string[]>([]);
const change = ref<Change | null>(null);
const current = ref('');
/** Waiting for the person to say yes in the browser. */
const away = ref(false);
/** Choosing the username of an account that is made with Discord. */
const naming = ref(false);
let gone = false;

const account = computed(() => overview.value?.account ?? null);
const mismatch = computed(() => Boolean(repeat.value) && repeat.value !== password.value);
const ready = computed(
  () =>
    Boolean(username.value.trim() && password.value) &&
    (way.value === 'login' || repeat.value === password.value) &&
    (way.value !== 'recover' || Boolean(code.value.trim())),
);
const when = (seconds: number) => new Date(seconds * 1000).toLocaleDateString(formatLocale.value, { dateStyle: 'medium' });

function forget() {
  password.value = '';
  repeat.value = '';
  current.value = '';
  code.value = '';
}
watch([tab, help, change], forget);

async function load() {
  error.value = '';
  try {
    overview.value = await api.publicOverview();
  } catch (e) {
    error.value = api.errorMessage(e);
  }
}

/** Another device may ask to come in, or approve this one, at any moment. */
const poll = setInterval(async () => {
  if (gone || document.hidden || working.value || !(account.value || number.value)) return;
  try {
    const fresh = await api.publicOverview();
    if (gone || working.value) return;
    overview.value = fresh;
    if (number.value && fresh.account) {
      number.value = null;
      toast('success', t('account.signedIn'));
    }
  } catch {
    // The next round tries again.
  }
}, 5000);

async function send(request: api.AccountRequest, success?: string) {
  working.value = true;
  const done = await run(async () => {
    const reply = await api.publicAccount(request);
    overview.value = reply.overview;
    number.value = reply.number;
    if (reply.codes.length) codes.value = reply.codes;
  }, success);
  working.value = false;
  if (done) {
    forget();
    change.value = null;
  }
  return done;
}

/** Goes to the browser to confirm with Discord and then does it. */
async function withDiscord(request: api.DiscordRequest, success?: string) {
  working.value = true;
  away.value = request.kind !== 'register';
  const page = { done: t('discord.pageDone'), refused: t('discord.pageRefused'), back: t('discord.pageBack') };
  let went = false;
  await run(async () => {
    const reply = await api.publicDiscord(request, page);
    if (!reply) return;
    went = true;
    overview.value = reply.overview;
    if (reply.codes.length) codes.value = reply.codes;
    naming.value = reply.suggestion !== null;
    if (reply.suggestion !== null) username.value = reply.suggestion;
  });
  working.value = false;
  away.value = false;
  if (!went) return;
  forget();
  change.value = null;
  if (success && !naming.value) toast('success', success);
}

function leaveNaming() {
  naming.value = false;
  username.value = '';
}

async function enter() {
  if (!ready.value) return;
  const who = { username: username.value, password: password.value };
  if (way.value === 'recover') await send({ kind: 'recover', ...who, code: code.value }, t('account.signedIn'));
  else await send({ kind: way.value, ...who }, way.value === 'login' ? t('account.signedIn') : undefined);
}

/** Confirm with Discord instead of the current password. */
const useDiscord = ref(false);
const byDiscord = computed(
  () => Boolean(account.value?.discord) && change.value !== 'link' && (!account.value?.hasPassword || useDiscord.value),
);
watch(change, () => {
  useDiscord.value = false;
});

async function apply() {
  if (!change.value) return;
  const kind = change.value;
  if (kind === 'password' && (!password.value || password.value !== repeat.value)) return;
  if (kind === 'link') {
    if (current.value || !account.value?.hasPassword) {
      await withDiscord({ kind, password: current.value }, t('discord.linkedDone'));
    }
    return;
  }
  if (byDiscord.value) {
    if (kind === 'password') await withDiscord({ kind, newPassword: password.value }, t('account.passwordChanged'));
    else await withDiscord({ kind }, kind === 'unlink' ? t('discord.unlinkedDone') : undefined);
    return;
  }
  if (!current.value) return;
  if (kind === 'password') {
    await send({ kind: 'password', password: current.value, newPassword: password.value }, t('account.passwordChanged'));
  } else if (kind === 'unlink') {
    await send({ kind: 'discordUnlink', password: current.value }, t('discord.unlinkedDone'));
  } else {
    await send({ kind, password: current.value });
  }
}

async function unlink(device: string) {
  const own = device === overview.value?.device;
  const { confirmed } = await confirm({
    title: own ? t('account.signOutTitle') : t('account.removeTitle'),
    text: own ? t('account.signOutText') : t('account.removeText'),
    confirmLabel: own ? t('account.signOut') : t('account.remove'),
    danger: true,
  });
  if (confirmed) await send({ kind: 'unlink', device });
}

const tabs = computed(() => [
  { value: 'register' as const, label: t('account.create'), icon: PlusIcon },
  { value: 'login' as const, label: t('account.login'), icon: LogInIcon },
  { value: 'recover' as const, label: t('account.recover'), icon: LockOpenIcon },
]);
const helps = computed(() => [
  { value: 'recover' as const, label: t('account.byCode'), icon: FileTextIcon },
  { value: 'ask' as const, label: t('account.byDevice'), icon: ServerIcon },
]);

onMounted(load);
onUnmounted(() => {
  gone = true;
  if (away.value) void api.publicDiscordCancel();
  clearInterval(poll);
});
</script>

<template>
  <section v-if="codes.length" class="max-w-xl">
    <h3 class="panel-title">{{ t('account.codesTitle') }}</h3>
    <p class="m-0 mt-1 leading-relaxed text-secondary">{{ t('account.codesText') }}</p>
    <ul class="m-0 my-4 grid list-none grid-cols-2 gap-2 p-0">
      <li v-for="c in codes" :key="c" class="select-all rounded-xl bg-surface-3 px-4 py-2.5 text-center font-mono text-contrast">{{ privateValue(c) }}</li>
    </ul>
    <div class="flex flex-wrap gap-2">
      <Button @click="copyText(codes.join('\n'))"><CopyIcon aria-hidden="true" /> {{ t('account.copyAll') }}</Button>
      <Button type="colored" @click="codes = []">{{ t('account.codesSaved') }}</Button>
    </div>
  </section>

  <Notice v-else-if="error" kind="error">
    {{ error }}
    <template #actions><Button @click="load">{{ t('common.retry') }}</Button></template>
  </Notice>
  <p v-else-if="!overview" class="m-0 text-secondary">{{ t('common.loading') }}</p>

  <section v-else-if="number" class="max-w-xl" aria-live="polite">
    <h3 class="panel-title">{{ t('account.waitingTitle') }}</h3>
    <p class="m-0 mt-1 leading-relaxed text-secondary">{{ t('account.waitingText') }}</p>
    <p class="m-0 my-5 text-5xl font-bold tabular-nums text-contrast">{{ privateValue(number) }}</p>
    <Button @click="number = null">{{ t('common.cancel') }}</Button>
  </section>

  <section v-else-if="away" class="max-w-xl" aria-live="polite">
    <h3 class="panel-title">{{ t('discord.awayTitle') }}</h3>
    <p class="m-0 mb-5 mt-1 leading-relaxed text-secondary">{{ t('discord.awayText') }}</p>
    <Button @click="api.publicDiscordCancel()">{{ t('common.cancel') }}</Button>
  </section>

  <form v-else-if="naming && !account" class="flex max-w-xl flex-col gap-5" novalidate @submit.prevent="withDiscord({ kind: 'register', username })">
    <div>
      <h3 class="panel-title">{{ t('discord.nameTitle') }}</h3>
      <p class="m-0 mt-1 leading-relaxed text-secondary">{{ t('discord.nameText') }}</p>
    </div>
    <div>
      <label for="discord-user" class="field-label">{{ t('account.username') }}</label>
      <Input id="discord-user" v-model="username" wrapper-class="w-full" autocomplete="username" autocapitalize="none" :spellcheck="false" :maxlength="24" />
    </div>
    <div class="flex flex-wrap gap-2">
      <Button type="colored" native-type="submit" :loading="working" :disabled="!username.trim()">{{ t('account.create') }}</Button>
      <Button @click="leaveNaming">{{ t('common.cancel') }}</Button>
    </div>
  </form>

  <section v-else-if="!account" class="max-w-xl">
    <p class="m-0 mb-5 leading-relaxed text-secondary">{{ t('account.text') }}</p>
    <template v-if="overview.discord">
      <DiscordButton class="w-full" :disabled="working" @click="withDiscord({ kind: 'enter' }, t('account.signedIn'))">{{ t('discord.continue') }}</DiscordButton>
      <p class="m-0 mt-2 text-sm leading-relaxed text-secondary">{{ t('discord.continueText') }}</p>
      <p class="or"><span>{{ t('discord.or') }}</span></p>
    </template>
    <TabBar v-model="tab" :tabs="tabs" :label="t('settings.section.account')" />
    <form class="mt-5 flex flex-col gap-5" novalidate @submit.prevent="enter">
      <TabBar v-if="tab === 'recover'" v-model="help" :tabs="helps" :label="t('account.recover')" />
      <p v-if="way === 'ask'" class="m-0 leading-relaxed text-secondary">{{ t('account.deviceHint') }}</p>
      <div>
        <label for="account-user" class="field-label">{{ t('account.username') }}</label>
        <Input id="account-user" v-model="username" wrapper-class="w-full" autocomplete="username" autocapitalize="none" :spellcheck="false" :maxlength="24" />
      </div>
      <div v-if="way === 'recover'">
        <label for="account-code" class="field-label">{{ t('account.code') }}</label>
        <Input id="account-code" v-model="code" wrapper-class="w-full" input-class="font-mono" autocomplete="off" autocapitalize="characters" :spellcheck="false" :maxlength="40" placeholder="XXXX-XXXX-XXXX-XXXX" />
        <p class="field-hint">{{ t('account.codeHint') }}</p>
      </div>
      <div>
        <label for="account-password" class="field-label">{{ tab === 'recover' ? t('account.newPassword') : t('account.password') }}</label>
        <Input id="account-password" v-model="password" type="password" wrapper-class="w-full" :autocomplete="way === 'login' ? 'current-password' : 'new-password'" :maxlength="128" />
        <p v-if="way !== 'login'" class="field-hint">{{ t('account.passwordHint') }}</p>
      </div>
      <div v-if="way !== 'login'">
        <label for="account-repeat" class="field-label">{{ t('account.repeatPassword') }}</label>
        <Input id="account-repeat" v-model="repeat" type="password" wrapper-class="w-full" autocomplete="new-password" :maxlength="128" :error="mismatch" />
        <p v-if="mismatch" class="field-error" role="alert">{{ t('account.passwordMismatch') }}</p>
      </div>
      <Notice v-if="way === 'register'" kind="warning">{{ t('account.warning') }}</Notice>
      <div>
        <Button type="colored" native-type="submit" :loading="working" :disabled="!ready">
          {{ { register: t('account.create'), login: t('account.login'), recover: t('account.recoverSend'), ask: t('account.askSend') }[way] }}
        </Button>
      </div>
    </form>
  </section>

  <div v-else class="flex max-w-xl flex-col gap-7">
    <div class="flex flex-wrap items-center gap-3">
      <div class="min-w-0 flex-1">
        <h3 class="panel-title break-words">{{ privateValue(account.username) }}</h3>
        <p class="m-0 text-secondary">{{ t('public.count', { used: overview.names.length, limit: overview.limit }) }}</p>
      </div>
      <Button :disabled="working" @click="unlink(overview.device)">{{ t('account.signOut') }}</Button>
    </div>

    <Notice v-for="w in account.waiting" :key="w.id" kind="warning">
      <p class="m-0 font-semibold text-contrast">{{ t('account.askedTitle', { device: privateValue(w.label) }) }}</p>
      <p class="m-0 mt-1">{{ t('account.askedText', { number: privateValue(w.number) }) }}</p>
      <template #actions>
        <Button :disabled="working" @click="send({ kind: 'decide', id: w.id, approve: false })">{{ t('account.reject') }}</Button>
        <Button type="colored" :disabled="working" @click="send({ kind: 'decide', id: w.id, approve: true })">{{ t('account.approve') }}</Button>
      </template>
    </Notice>

    <section>
      <h3 class="panel-title">{{ t('account.devices') }}</h3>
      <ul class="m-0 mt-1 list-none p-0">
        <li v-for="d in account.devices" :key="d.id" class="row">
          <div class="min-w-40 flex-1">
            <p class="m-0 font-semibold text-contrast">
              {{ privateValue(d.label) }}<template v-if="d.id === overview.device"> · {{ t('account.thisDevice') }}</template>
            </p>
            <p class="m-0 text-sm text-secondary">{{ when(d.added) }}</p>
          </div>
          <Button v-if="d.id !== overview.device" :disabled="working" :aria-label="`${t('account.remove')}: ${privateValue(d.label)}, ${when(d.added)}`" @click="unlink(d.id)">
            {{ t('account.remove') }}
          </Button>
        </li>
      </ul>
    </section>

    <section>
      <h3 class="panel-title">{{ t('account.security') }}</h3>
      <p class="m-0 mt-1 text-secondary">{{ t('account.codesLeft', { count: account.codes }) }}</p>
      <div v-if="(overview.discord || account.discord) && !change" class="mt-3 flex flex-wrap items-center gap-3 rounded-xl border border-solid border-surface-5 bg-surface-2 p-4">
        <div class="min-w-48 flex-1">
          <p class="m-0 break-words font-semibold text-contrast">Discord<template v-if="account.discord"> · {{ privateValue(account.discord) }}</template></p>
          <p class="m-0 mt-0.5 text-sm text-secondary">{{ t(account.discord ? 'discord.linkedText' : 'discord.linkText') }}</p>
        </div>
        <Button v-if="account.discord" @click="change = 'unlink'">{{ t('discord.unlink') }}</Button>
        <DiscordButton v-else @click="change = 'link'">{{ t('discord.link') }}</DiscordButton>
      </div>
      <div v-if="!change" class="mt-3 flex flex-wrap gap-2">
        <Button @click="change = 'password'">{{ t(account.hasPassword ? 'account.changePassword' : 'discord.createPassword') }}</Button>
        <Button @click="change = 'codes'">{{ t('account.newCodes') }}</Button>
        <Button @click="change = 'delete'">{{ t('account.delete') }}</Button>
      </div>
      <form v-else class="mt-4 flex flex-col gap-4" novalidate @submit.prevent="apply">
        <Notice v-if="change === 'delete'" kind="warning">{{ t('account.deleteText') }}</Notice>
        <p v-else-if="change === 'codes'" class="m-0 text-secondary">{{ t('account.newCodesText') }}</p>
        <p v-else-if="change === 'link'" class="m-0 leading-relaxed text-secondary">{{ t('discord.linkConfirm') }}</p>
        <p v-else-if="change === 'unlink'" class="m-0 leading-relaxed text-secondary">{{ t(account.hasPassword ? 'discord.unlinkConfirm' : 'discord.onlyWay') }}</p>
        <div v-if="!byDiscord">
          <label for="account-current" class="field-label">{{ t('account.currentPassword') }}</label>
          <Input id="account-current" v-model="current" type="password" wrapper-class="w-full" autocomplete="current-password" :maxlength="128" />
          <button v-if="account.discord && change !== 'link'" type="button" class="instead" @click="useDiscord = true">{{ t('discord.instead') }}</button>
        </div>
        <p v-else-if="account.hasPassword || change !== 'unlink'" class="m-0 text-secondary">{{ t('discord.willConfirm') }}</p>
        <div v-if="change === 'password'">
          <label for="account-new" class="field-label">{{ t('account.newPassword') }}</label>
          <Input id="account-new" v-model="password" type="password" wrapper-class="w-full" autocomplete="new-password" :maxlength="128" />
          <p class="field-hint">{{ t('account.passwordHint') }}</p>
        </div>
        <div v-if="change === 'password'">
          <label for="account-new-repeat" class="field-label">{{ t('account.repeatPassword') }}</label>
          <Input id="account-new-repeat" v-model="repeat" type="password" wrapper-class="w-full" autocomplete="new-password" :maxlength="128" :error="mismatch" />
          <p v-if="mismatch" class="field-error" role="alert">{{ t('account.passwordMismatch') }}</p>
        </div>
        <div class="flex flex-wrap gap-2">
          <Button type="colored" :color="change === 'delete' ? 'red' : 'brand'" native-type="submit" :loading="working" :disabled="(!byDiscord && !current) || (change === 'password' && (!password || repeat !== password)) || (change === 'unlink' && !account.hasPassword)">
            {{ { password: t(account.hasPassword ? 'account.changePassword' : 'discord.createPassword'), codes: t('account.newCodes'), delete: t('account.delete'), link: t('discord.link'), unlink: t('discord.unlink') }[change] }}
          </Button>
          <Button @click="change = null">{{ t('common.cancel') }}</Button>
        </div>
      </form>
    </section>
  </div>
</template>

<style scoped>
.or {
  display: flex;
  align-items: center;
  gap: 0.75rem;
  margin: 1.25rem 0;
  color: var(--color-secondary);
  font-size: 0.875rem;
}
.or::before,
.or::after {
  flex: 1;
  height: 1px;
  background: var(--surface-5);
  content: '';
}
.instead {
  margin-top: 0.5rem;
  border: 0;
  background: none;
  padding: 0;
  color: var(--color-secondary);
  font-size: 0.875rem;
  text-decoration: underline;
  cursor: pointer;
}
</style>
