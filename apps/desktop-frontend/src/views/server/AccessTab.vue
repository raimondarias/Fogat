<script setup lang="ts">
import { LinkIcon, PencilIcon, PlusIcon, TrashIcon } from '@orbiont/assets';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { computed, onMounted, onUnmounted, ref } from 'vue';

import { profileOf } from '../../access';
import * as api from '../../api';
import AccessWindow from '../../components/AccessWindow.vue';
import CopyField from '../../components/CopyField.vue';
import LinkWindow from '../../components/LinkWindow.vue';
import Notice from '../../components/Notice.vue';
import { confirm } from '../../composables/feedback';
import { privateValue } from '../../composables/privacy';
import { run } from '../../composables/servers';
import { openSettings, settingsSection } from '../../composables/settingsWindow';
import { formatDate, t, tBackend, type TextKey } from '../../i18n';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

/** People who may use this server, each with their own Discord account. */
const props = defineProps<{ serverId: number }>();
const PANEL = 'https://app.xero.lol/#shared';

const overview = ref<api.GuestsOverview | null>(null);
const error = ref('');
/** Whether this PC's account has a Discord, which inviting takes. */
const linked = ref<boolean | null>(null);
/** The person being changed, or nobody for a new one. */
const editing = ref<{ guest: api.Guest | null } | null>(null);
const shown = ref<api.GuestLink | null>(null);
const working = ref('');
const people = computed(() => overview.value?.people ?? []);

/** What our servers said last is not lost by looking only at this PC. */
function show(next: api.GuestsOverview) {
  const before = new Map(people.value.map((one) => [one.person, one.state]));
  for (const one of next.people) one.state ??= before.get(one.person) ?? null;
  overview.value = next;
}
async function load(sync = true) {
  try {
    show(await api.guestsOverview(props.serverId, sync));
    error.value = '';
  } catch (e) {
    error.value = api.errorMessage(e);
  }
}
async function checkAccount() {
  try {
    linked.value = Boolean((await api.publicOverview()).account?.discord);
  } catch {
    // Without a connection it is said when inviting.
    linked.value = null;
  }
}

const when = (seconds: number) => formatDate(new Date(seconds * 1000).toISOString(), true);
const isOver = (one: api.Guest) => one.until !== null && one.until * 1000 <= Date.now();
function status(one: api.Guest) {
  if (isOver(one)) return t('access.over', { date: when(one.until ?? 0) });
  if (one.connected) return t('phones.connected');
  if (one.state === 'declined') return t('access.declined');
  if (one.state === 'pending') return t('access.pending');
  const seen = Math.max(0, ...one.devices.map((device) => device.lastSeen ?? 0));
  return seen ? t('phones.seen', { date: when(seen) }) : t('phones.never');
}
const nameOf = (one: api.Guest) => privateValue(one.name ?? one.person);

async function remove(one: api.Guest) {
  const { confirmed } = await confirm({
    title: t('phones.removeTitle', { name: nameOf(one) }),
    text: t('access.removeText'),
    confirmLabel: t('phones.remove'),
    danger: true,
  });
  if (!confirmed) return;
  working.value = one.person;
  await run(async () => show(await api.guestRemove(props.serverId, one.person)), t('phones.removed', { name: nameOf(one) }));
  working.value = '';
}
async function forget(one: api.Guest, device: api.Guest['devices'][number]) {
  await run(() => api.guestForgetDevice(device.id), t('access.deviceRemoved', { name: nameOf(one) }));
  await load(false);
}
function saved(next: api.GuestsOverview) {
  show(next);
  editing.value = null;
}
/** A new link opens at once: what is left is sending it. */
function linkMade(next: api.GuestsOverview) {
  saved(next);
  shown.value = next.links.at(-1) ?? null;
}
async function removeLink(one: api.GuestLink) {
  const { confirmed } = await confirm({ title: t('access.linkRemove'), text: t('access.linkRemoveText'), confirmLabel: t('access.linkRemove'), danger: true });
  if (!confirmed) return;
  working.value = one.id;
  await run(async () => show(await api.guestLinkRemove(props.serverId, one.id)), t('access.linkRemoved'));
  working.value = '';
}

let unlisten: UnlistenFn | undefined;
let gone = false;
/** Whoever was invited may answer at any moment. */
const poll = setInterval(() => {
  if (!document.hidden && people.value.some((one) => one.state === 'pending')) void load();
  if (linked.value === false && !settingsSection.value) void checkAccount();
}, 15_000);
onMounted(async () => {
  void load();
  void checkAccount();
  const stop = await listen('remote-changed', () => load(false));
  if (gone) stop();
  else unlisten = stop;
});
onUnmounted(() => {
  gone = true;
  clearInterval(poll);
  unlisten?.();
});
</script>

<template>
  <Notice v-if="error" kind="error">
    {{ error }}
    <template #actions><Button @click="load()">{{ t('common.retry') }}</Button></template>
  </Notice>
  <p v-else-if="!overview" class="m-0 text-secondary">{{ t('common.loading') }}</p>
  <div v-else class="flex flex-col gap-4">
    <Notice v-if="overview.error" kind="warning">{{ tBackend(overview.error) }}</Notice>
    <section class="panel">
      <div class="flex flex-wrap items-start gap-4">
        <div class="min-w-64 flex-1">
          <h2 class="panel-title">{{ t('access.title') }}</h2>
          <p class="m-0 mt-1 max-w-3xl leading-relaxed text-secondary">{{ t('access.text') }}</p>
        </div>
        <Button v-if="linked !== false" type="colored" @click="editing = { guest: null }"><PlusIcon aria-hidden="true" /> {{ t('access.add') }}</Button>
      </div>
      <Notice v-if="linked === false" class="mt-4">
        {{ t('access.needsDiscord') }}
        <template #actions><Button type="colored" @click="openSettings('account')">{{ t('access.openAccount') }}</Button></template>
      </Notice>

      <ul v-if="overview.links.length" class="m-0 mt-3 list-none p-0" :aria-label="t('access.linkUnused')">
        <li v-for="one in overview.links" :key="one.id" class="row">
          <div class="min-w-48 flex-1">
            <p class="m-0 font-semibold text-contrast">{{ t('access.linkUnused') }}</p>
            <p class="m-0 text-sm text-secondary">{{ t('access.linkExpires', { date: when(one.expires) }) }}</p>
            <p class="m-0 mt-1 text-sm">
              <span class="font-semibold text-contrast">{{ t(`access.profile.${profileOf(one.may)}`) }}</span>
              <template v-if="one.may.length"> · {{ one.may.map((what) => t(`access.may.${what}`)).join(', ') }}</template>
            </p>
          </div>
          <Button icon-only :aria-label="t('access.linkReady')" :title="t('access.linkReady')" @click="shown = one"><LinkIcon aria-hidden="true" /></Button>
          <Button icon-only :disabled="working === one.id" :aria-label="t('access.linkRemove')" :title="t('access.linkRemove')" @click="removeLink(one)"><TrashIcon aria-hidden="true" /></Button>
        </li>
      </ul>
      <ul v-if="people.length" class="m-0 mt-3 list-none p-0">
        <li v-for="one in people" :key="one.person" class="row">
          <div class="min-w-48 flex-1">
            <p class="m-0 break-words font-semibold text-contrast" dir="auto">{{ nameOf(one) }}</p>
            <p class="m-0 text-sm text-secondary" aria-live="polite">
              {{ status(one) }}<template v-if="one.until && !isOver(one)"> · {{ t('access.ends', { date: when(one.until) }) }}</template>
            </p>
            <p class="m-0 mt-1 text-sm">
              <span class="font-semibold text-contrast">{{ t(`access.profile.${profileOf(one.may)}`) }}</span>
              <template v-if="one.may.length"> · {{ one.may.map((what) => t(`access.may.${what}`)).join(', ') }}</template>
            </p>
            <details v-if="one.devices.length" class="mt-1 text-sm">
              <summary class="cursor-pointer rounded text-secondary">{{ t('access.devices', { count: one.devices.length }) }}</summary>
              <ul class="m-0 mt-1 list-none p-0">
                <li v-for="device in one.devices" :key="device.id" class="flex flex-wrap items-center gap-x-3 py-1">
                  <span class="min-w-0 break-words">{{ privateValue(device.label) }}</span>
                  <span v-if="device.lastSeen" class="text-secondary">{{ t('phones.seen', { date: when(device.lastSeen) }) }}</span>
                  <button type="button" class="link-button" @click="forget(one, device)">{{ t('phones.remove') }}</button>
                </li>
              </ul>
            </details>
          </div>
          <Button icon-only :aria-label="`${t('access.edit')}: ${nameOf(one)}`" :title="t('access.edit')" @click="editing = { guest: one }"><PencilIcon aria-hidden="true" /></Button>
          <Button icon-only :disabled="working === one.person" :aria-label="`${t('phones.remove')}: ${nameOf(one)}`" :title="t('phones.remove')" @click="remove(one)"><TrashIcon aria-hidden="true" /></Button>
        </li>
      </ul>
      <p v-else-if="linked !== false && !overview.links.length" class="m-0 mt-4 text-secondary">{{ t('access.nobody') }}</p>
    </section>

    <section v-if="people.some((one) => one.state === 'pending')" class="panel">
      <h2 class="panel-title">{{ t('access.howTitle') }}</h2>
      <p class="m-0 mb-4 mt-1 max-w-3xl leading-relaxed text-secondary">{{ t('access.howText') }}</p>
      <CopyField :value="PANEL" />
    </section>

    <section v-if="overview.log.length" class="panel">
      <h2 class="panel-title">{{ t('access.log') }}</h2>
      <ul class="m-0 mt-2 max-h-72 list-none overflow-y-auto p-0" tabindex="0" :aria-label="t('access.log')">
        <li v-for="(deed, i) in overview.log" :key="`${deed.at}-${i}`" class="flex flex-wrap gap-x-3 py-1.5 text-sm">
          <span class="text-secondary">{{ when(deed.at) }}</span>
          <span class="min-w-0 flex-1 break-words">
            {{ privateValue(deed.name) }} · {{ t(`phones.deed.${deed.action}` as TextKey) }}<template v-if="deed.detail"> · {{ privateValue(deed.detail) }}</template>
            <span v-if="!deed.ok" class="text-red"> · {{ t('phones.failed') }}</span>
          </span>
        </li>
      </ul>
    </section>
  </div>

  <AccessWindow v-if="editing" :server-id="serverId" :guest="editing.guest" :known="people.map((one) => one.person)" @close="editing = null" @saved="saved" @linked="linkMade" />
  <LinkWindow v-if="shown" :address="shown.address" :expires="shown.expires" @close="shown = null" />
</template>
