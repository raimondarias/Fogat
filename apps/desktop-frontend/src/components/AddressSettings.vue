<script setup lang="ts">
import { CopyIcon, GlobeIcon, TrashIcon } from '@orbiont/assets';
import { computed, onMounted, ref } from 'vue';

import * as api from '../api';
import { confirm } from '../composables/feedback';
import { privateValue } from '../composables/privacy';
import { DOMAIN, NEAREST, useRegions } from '../composables/publicAddress';
import { copyText, run, servers, states } from '../composables/servers';
import { openSettings } from '../composables/settingsWindow';
import { t } from '../i18n';
import Notice from './Notice.vue';
import Select from './Select.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

/** Every address of this PC under xero.lol, and the server each one leads to. */
const overview = ref<api.PublicOverview | null>(null);
const names = ref<Record<string, number>>({});
const pings = ref<[string, number][]>([]);
const error = ref('');
const working = ref(false);
const name = ref('');
const region = ref(NEAREST);
/** Server of the new address; empty for none. */
const target = ref('');

const { cityOf, nearest, regionOptions } = useRegions(overview, pings);
const full = computed(() => Boolean(overview.value && overview.value.names.length >= overview.value.limit));
const serverOptions = computed(() => [
  { value: '', label: t('addresses.none') },
  ...servers.value.map((server) => ({ value: String(server.id), label: server.name })),
]);

const host = (of: string) => `${of}.${DOMAIN}`;
const serverName = (id: number) => servers.value.find((server) => server.id === id)?.name;
const valueOf = (of: string) => {
  const id = names.value[of];
  return id !== undefined && serverName(id) !== undefined ? String(id) : '';
};

/** Where it is in use, if that is another device of the account. */
const away = (of: string) => {
  const holder = overview.value?.names.find((n) => n.name === of)?.holder;
  return holder && !holder.here ? holder : undefined;
};

async function load() {
  error.value = '';
  try {
    const [fresh, holders] = await Promise.all([api.publicOverview(), api.publicNames()]);
    overview.value = fresh;
    names.value = holders;
    // Only to say how far each place is: the page does not wait for it.
    if (fresh.regions.length > 1 && !pings.value.length) {
      api.publicMeasure(fresh.regions).then((found) => (pings.value = found), () => undefined);
    }
  } catch (e) {
    error.value = api.errorMessage(e);
  }
}

/** Asks first if giving `serverId` this address takes something away from anyone. */
async function accepted(address: string, serverId: number | null): Promise<boolean> {
  const effects: string[] = [];
  const previous = overview.value?.names.find((n) => n.name !== address && names.value[n.name] === serverId)?.name;
  if (serverId !== null && previous) {
    const server = serverName(serverId) ?? '';
    effects.push(t('addresses.willFree', { server, address: host(previous) }));
    if (states.value[serverId]?.running) effects.push(t('addresses.willDisconnect', { address: host(previous) }));
  }
  const owner = names.value[address];
  if (owner !== undefined && owner !== serverId && states.value[owner]?.running) {
    effects.push(t('addresses.willDisconnect', { address: host(address) }));
  }
  const there = away(address);
  if (there && serverId !== null) effects.push(t('addresses.willMove', { address: host(address), server: there.server, device: there.device }));
  if (!effects.length) return true;
  const { confirmed } = await confirm({
    title: t('addresses.changeTitle'),
    text: effects.join(' '),
    confirmLabel: t('addresses.change'),
  });
  return confirmed;
}

async function assign(address: string, value: string) {
  if (working.value || value === valueOf(address)) return;
  working.value = true;
  const serverId = value ? Number(value) : null;
  // The list is not touched until it is done: cancelling leaves it as it was.
  if (await accepted(address, serverId)) {
    await run(() => api.publicAssign(address, serverId), t('addresses.saved'));
    await load();
  }
  working.value = false;
}

async function remove(address: string) {
  if (working.value) return;
  const { confirmed } = await confirm({
    title: t('addresses.removeTitle', { address: host(address) }),
    text: t('addresses.removeText'),
    confirmLabel: t('addresses.remove'),
    danger: true,
  });
  if (!confirmed) return;
  working.value = true;
  await run(() => api.publicDelete(address), t('addresses.removed', { address: host(address) }));
  await load();
  working.value = false;
}

async function create() {
  const wanted = name.value.trim();
  if (!wanted || working.value || full.value) return;
  working.value = true;
  const serverId = target.value ? Number(target.value) : null;
  if (await accepted(wanted, serverId)) {
    const place = region.value === NEAREST ? nearest.value : region.value;
    let created = '';
    const done = await run(async () => {
      created = await api.publicCreate(wanted, place);
    });
    if (done) {
      name.value = '';
      target.value = '';
      // If this fails the address stays in the list, free.
      await run(
        async () => {
          if (serverId !== null) await api.publicAssign(created, serverId);
        },
        t('addresses.created', { address: host(created) }),
      );
      await load();
    }
  }
  working.value = false;
}

onMounted(load);
</script>

<template>
  <section class="flex max-w-2xl flex-col gap-5">
    <p class="m-0 leading-relaxed text-secondary">{{ t('addresses.text') }}</p>

    <Notice v-if="error" kind="error">
      {{ error }}
      <template #actions>
        <Button @click="load">{{ t('common.retry') }}</Button>
      </template>
    </Notice>
    <p v-if="!overview && !error" class="m-0 text-secondary" aria-live="polite">{{ t('common.loading') }}</p>

    <template v-if="overview">
      <p v-if="!overview.names.length" class="m-0 text-secondary">{{ t('addresses.empty') }}</p>
      <ul v-else class="m-0 list-none p-0">
        <li v-for="item in overview.names" :key="item.name" class="row">
          <div class="min-w-48 flex-1">
            <div class="flex items-center gap-1.5">
              <h3 class="m-0 min-w-0 break-all text-base font-semibold text-contrast">{{ privateValue(host(item.name)) }}</h3>
              <Button
                icon-only size="xs"
                :aria-label="`${t('common.copy')}: ${host(item.name)}`"
                :title="t('common.copy')"
                @click="copyText(host(item.name))"
              >
                <CopyIcon aria-hidden="true" />
              </Button>
            </div>
            <p class="m-0 text-sm text-secondary">{{ cityOf(item.region) }}</p>
            <p v-if="away(item.name)" class="m-0 break-words text-sm text-secondary">
              {{ t('addresses.elsewhere', { device: away(item.name)!.device, server: away(item.name)!.server }) }}
            </p>
          </div>
          <div class="w-56">
            <Select
              :model-value="valueOf(item.name)"
              :options="serverOptions"
              :prefix="t('addresses.server')"
              :aria-label="`${t('addresses.server')}: ${host(item.name)}`"
              :disabled="working"
              @update:model-value="assign(item.name, $event)"
            />
          </div>
          <Button
            icon-only
            :disabled="working"
            :aria-label="`${t('addresses.remove')}: ${host(item.name)}`"
            :title="t('addresses.remove')"
            @click="remove(item.name)"
          >
            <TrashIcon aria-hidden="true" />
          </Button>
        </li>
      </ul>

      <Notice v-if="!overview.account && overview.names.length">
        {{ t('public.keep') }}
        <template #actions>
          <Button @click="openSettings('account')">{{ t('account.create') }}</Button>
        </template>
      </Notice>

      <form class="panel flex flex-col gap-4" novalidate @submit.prevent="create">
        <div>
          <h3 class="panel-title">{{ t('addresses.new') }}</h3>
          <p class="field-hint">{{ t('public.count', { used: overview.names.length, limit: overview.limit }) }}<template v-if="!overview.account"> {{ t('addresses.more') }}</template></p>
        </div>
        <div>
          <label for="address-name" class="field-label">{{ t('public.name') }}</label>
          <div class="flex items-center gap-2">
            <Input
              id="address-name"
              v-model="name"
              wrapper-class="flex-1"
              :placeholder="t('public.example')"
              :maxlength="24"
              :disabled="full"
              autocomplete="off"
              aria-describedby="address-domain"
            />
            <span id="address-domain" class="font-semibold text-contrast">.{{ DOMAIN }}</span>
          </div>
        </div>
        <div v-if="overview.regions.length > 1">
          <label for="address-region" class="field-label">{{ t('public.region') }}</label>
          <Select id="address-region" v-model="region" :options="regionOptions" :disabled="full" />
        </div>
        <div>
          <label for="address-server" class="field-label">{{ t('addresses.serverOptional') }}</label>
          <Select id="address-server" v-model="target" :options="serverOptions" :disabled="full" />
        </div>
        <div>
          <Button type="colored" native-type="submit" :loading="working" :disabled="full || !name.trim()">
            <GlobeIcon aria-hidden="true" /> {{ t('addresses.create') }}
          </Button>
        </div>
      </form>
    </template>
  </section>
</template>
