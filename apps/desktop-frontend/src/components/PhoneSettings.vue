<script setup lang="ts">
import { CopyIcon, PencilIcon, PlusIcon } from '@orbiont/assets';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { computed, onMounted, onUnmounted, ref } from 'vue';

import * as api from '../api';
import { ask, confirm } from '../composables/feedback';
import { privateValue, streamerMode } from '../composables/privacy';
import { copyText, run } from '../composables/servers';
import { formatDate, t, tBackend, type TextKey } from '../i18n';
import Notice from './Notice.vue';
import QrCode from './QrCode.vue';
import Select from './Select.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

/** The phones that control this PC. As many as wanted, each with its permission. */
const overview = ref<api.RemoteOverview | null>(null);
const error = ref('');
const link = ref('');
const until = ref(0);
const now = ref(Date.now());
const adding = ref(false);
const left = computed(() => Math.max(0, Math.ceil((until.value - now.value) / 1000)));
const clock = computed(() => `${Math.floor(left.value / 60)}:${String(left.value % 60).padStart(2, '0')}`);
const roles = computed(() => (['view', 'moderate', 'admin'] as const).map((value) => ({ value, label: t(`phones.role.${value}`) })));

async function load() {
  try {
    overview.value = await api.remoteOverview();
    error.value = '';
    // A phone has used the code: here is another one for the next.
    if (adding.value && link.value && !overview.value.inviting && left.value > 0) await renew();
  } catch (e) {
    error.value = api.errorMessage(e);
  }
}
async function renew() {
  link.value = '';
  const good = await run(async () => {
    const made = await api.remoteInvite();
    link.value = made.link;
    until.value = Date.now() + made.seconds * 1000;
    now.value = Date.now();
  });
  if (!good) adding.value = false;
}
async function add() {
  adding.value = true;
  await renew();
}
async function stop() {
  adding.value = false;
  link.value = '';
  await run(api.remoteStopInviting);
}
const setRole = async (phone: api.Phone, role: string) => {
  await run(() => api.remoteSetRole(phone.id, role as api.PhoneRole));
  await load();
};
async function rename(phone: api.Phone) {
  const name = await ask({ title: t('serverMenu.renameTitle', { name: privateValue(phone.name) }), label: t('create.name'), value: phone.name, confirmLabel: t('common.save') });
  if (!name || name === phone.name) return;
  await run(() => api.remoteRename(phone.id, name.slice(0, 40)));
  await load();
}
async function remove(phone: api.Phone) {
  const { confirmed } = await confirm({
    title: t('phones.removeTitle', { name: phone.name }),
    text: t('phones.removeText'),
    confirmLabel: t('phones.remove'),
    danger: true,
  });
  if (!confirmed) return;
  await run(() => api.remoteRemove(phone.id), t('phones.removed', { name: phone.name }));
  await load();
}
const when = (seconds: number) => formatDate(new Date(seconds * 1000).toISOString(), true);

let unlisten: UnlistenFn | undefined;
const timer = setInterval(() => (now.value = Date.now()), 1000);
onMounted(async () => {
  unlisten = await listen('remote-changed', load);
  await load();
});
onUnmounted(() => {
  unlisten?.();
  clearInterval(timer);
  if (adding.value) void api.remoteStopInviting();
});
</script>

<template>
  <Notice v-if="error" kind="error">
    {{ error }}
    <template #actions><Button @click="load">{{ t('common.retry') }}</Button></template>
  </Notice>
  <p v-else-if="!overview" class="m-0 text-secondary">{{ t('common.loading') }}</p>
  <div v-else class="flex max-w-2xl flex-col gap-7">
    <Notice v-if="overview.error" kind="error">
      {{ tBackend(overview.error) }}
    </Notice>

    <section v-if="adding" class="flex flex-wrap items-start gap-6">
      <div class="w-72 shrink-0">
        <QrCode v-if="link && left && !streamerMode" :text="link" :label="t('phones.qr')" />
        <div v-else class="flex aspect-square items-center justify-center rounded-2xl bg-surface-3 p-4 text-center text-secondary">
          <span v-if="streamerMode">{{ t('privacy.qrHidden') }}</span>
          <Button v-else-if="link" @click="renew">{{ t('phones.renew') }}</Button>
        </div>
      </div>
      <div class="flex min-w-64 flex-1 flex-col gap-3">
        <h3 class="panel-title">{{ t('phones.scanTitle') }}</h3>
        <p class="m-0 leading-relaxed text-secondary">{{ t('phones.scanText') }}</p>
        <p class="m-0 text-sm text-secondary">
          {{ !link ? t('common.loading') : left ? t('phones.expires', { time: clock }) : t('phones.expired') }}
        </p>
        <div class="flex flex-wrap gap-2">
          <Button :disabled="!link || !left" @click="copyText(link)"><CopyIcon aria-hidden="true" /> {{ t('phones.copyLink') }}</Button>
          <Button @click="stop">{{ t('phones.done') }}</Button>
        </div>
      </div>
    </section>

    <section>
      <div class="flex flex-wrap items-start gap-4">
        <div class="min-w-64 flex-1">
          <h3 class="panel-title">{{ t('phones.title') }}</h3>
          <p class="m-0 mt-1 leading-relaxed text-secondary">{{ t('phones.text') }}</p>
        </div>
        <Button v-if="!adding" type="colored" @click="add"><PlusIcon aria-hidden="true" /> {{ t('phones.add') }}</Button>
      </div>
      <ul v-if="overview.phones.length" class="m-0 mt-2 list-none p-0">
        <li v-for="phone in overview.phones" :key="phone.id" class="row">
          <div class="min-w-40 flex-1">
            <p class="m-0 break-words font-semibold text-contrast" dir="auto">{{ privateValue(phone.name) }}</p>
            <p class="m-0 text-sm text-secondary">
              {{ phone.connected ? t('phones.connected') : phone.lastSeen ? t('phones.seen', { date: when(phone.lastSeen) }) : t('phones.never') }}
            </p>
          </div>
          <Button icon-only :aria-label="`${t('serverMenu.rename')}: ${privateValue(phone.name)}`" :title="t('serverMenu.rename')" @click="rename(phone)"><PencilIcon aria-hidden="true" /></Button>
          <div class="w-44">
            <Select :model-value="phone.role" :options="roles" :aria-label="`${t('phones.roleLabel')}: ${phone.name}`" @update:model-value="setRole(phone, $event)" />
          </div>
          <Button :aria-label="`${t('phones.remove')}: ${privateValue(phone.name)}`" @click="remove(phone)">{{ t('phones.remove') }}</Button>
        </li>
      </ul>
      <p v-if="overview.phones.length && !overview.online" class="m-0 mt-3 text-sm text-secondary" aria-live="polite">{{ t('phones.offline') }}</p>
    </section>

    <section v-if="overview.log.length">
      <h3 class="panel-title">{{ t('phones.log') }}</h3>
      <ul class="m-0 mt-2 max-h-72 list-none overflow-y-auto p-0" tabindex="0" :aria-label="t('phones.log')">
        <li v-for="(deed, i) in overview.log" :key="`${deed.at}-${i}`" class="flex flex-wrap gap-x-3 py-1.5 text-sm">
          <span class="text-secondary">{{ when(deed.at) }}</span>
          <span class="min-w-0 flex-1 break-words">
            {{ privateValue(deed.device) }} · {{ t(`phones.deed.${deed.action}` as TextKey) }}<template v-if="deed.detail"> · {{ privateValue(deed.detail) }}</template>
            <span class="text-secondary"> · {{ privateValue(deed.server) }}</span>
            <span v-if="!deed.ok" class="text-red"> · {{ t('phones.failed') }}</span>
          </span>
        </li>
      </ul>
    </section>
  </div>
</template>
