<script setup lang="ts">
import { BoxImportIcon, ExternalIcon, PlayIcon, PlusIcon, StopCircleIcon } from '@orbiont/assets';
import { computed } from 'vue';
import { RouterLink, useRouter } from 'vue-router';

import { openLink } from '../api';
import FarDevices from '../components/FarDevices.vue';
import PackCard from '../components/PackCard.vue';
import PixelBanner from '../components/PixelBanner.vue';
import ServerMenu from '../components/ServerMenu.vue';
import Notice from '../components/Notice.vue';
import StatusBadge from '../components/StatusBadge.vue';
import { newServerPacks } from '../composables/modpacks';
import {
  loaded,
  loadError,
  pending,
  refreshServers,
  run,
  servers,
  slowStops,
  start,
  states,
  statusOf,
  stop,
} from '../composables/servers';
import { t, tn } from '../i18n';
import { softwareIcon } from '../softwareIcons';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

const router = useRouter();

/** If it takes too long, its page explains it and offers to force it. */
async function onStop(id: number) {
  await stop(id);
  if (slowStops.value[id] && states.value[id]?.running) void router.push(`/server/${id}`);
}

const summary = computed(() => {
  const all = Object.values(states.value);
  const running = all.filter((state) => state.running).length;
  const players = all.reduce((total, state) => total + state.players.length, 0);
  if (!running) return t('servers.allStopped');
  return `${tn('servers.running', running)} · ${tn('players.online', players)}`;
});

function playersText(id: number): string {
  const state = states.value[id];
  if (!state?.ready) return '';
  return t('players.count', { online: state.players.length, max: state.maxPlayers ?? 20 });
}
</script>

<template>
  <section class="banner welcome rounded-2xl">
    <PixelBanner scene="welcome" animated class="absolute inset-0" />
    <div class="welcome-text relative flex flex-col items-start justify-center" :class="loaded && !loadError && !servers.length && !newServerPacks.length ? 'welcome-large' : ''">
      <h1 class="page-title !text-white">
        {{ servers.length ? t('servers.title') : t('servers.emptyTitle') }}
      </h1>
      <p class="m-0 mt-1 max-w-sm leading-relaxed text-[#dfe4f5]" aria-live="polite">
        {{ !loaded ? t('common.loading') : servers.length ? summary : t('servers.emptyHint') }}
      </p>
      <div class="mt-4 flex flex-wrap gap-2">
        <Button type="colored" data-tour="welcome-create" @click="router.push('/create')">
          <PlusIcon aria-hidden="true" /> {{ t('servers.create') }}
        </Button>
        <Button data-tour="welcome-import" @click="router.push('/import')">
          <BoxImportIcon aria-hidden="true" /> {{ t('servers.import') }}
        </Button>
      </div>
    </div>
  </section>

  <Notice v-if="loadError" kind="error" class="mt-6">
    {{ t('servers.loadError', { error: loadError }) }}
    <template #actions>
      <Button @click="refreshServers">{{ t('common.retry') }}</Button>
    </template>
  </Notice>

  <ul v-else-if="servers.length || newServerPacks.length" class="stagger m-0 mt-5 grid list-none grid-cols-2 gap-4 p-0">
    <PackCard v-for="pack in newServerPacks" :key="pack.id" :pack="pack" />
    <li v-for="server in servers" :key="server.id" class="banner-card">
      <div class="banner h-24"><PixelBanner :scene="server.kind" animated /></div>
      <div class="flex flex-1 flex-col p-4 pt-0">
        <span class="card-icon">
          <img :src="softwareIcon(server.kind)" alt="" class="size-10 object-contain" />
        </span>
        <h2 class="m-0 mt-2 truncate text-lg font-bold">
          <!-- The link covers the whole card; the buttons stay above it. -->
          <RouterLink :to="`/server/${server.id}`" class="row-link text-contrast no-underline" dir="auto">
            {{ server.name }}
          </RouterLink>
        </h2>
        <p class="m-0 text-sm text-secondary">{{ server.kind }} {{ server.version }}</p>
        <div class="mt-3 flex min-h-9 items-center gap-3">
          <div class="min-w-0 flex-1">
            <StatusBadge :status="statusOf(server.id)" />
            <p v-if="playersText(server.id)" class="m-0 ps-4 text-sm text-secondary">{{ playersText(server.id) }}</p>
          </div>
          <div class="relative flex shrink-0 gap-2">
            <Button
              v-if="['stopped', 'asleep'].includes(statusOf(server.id))"
              type="colored"
              :disabled="states[server.id]?.busy"
              :aria-label="`${t(statusOf(server.id) === 'asleep' ? 'actions.wake' : 'actions.start')}: ${server.name}`"
              @click="start(server.id)"
            >
              <PlayIcon aria-hidden="true" /> {{ t(statusOf(server.id) === 'asleep' ? 'actions.wake' : 'actions.start') }}
            </Button>
            <Button
              v-else-if="states[server.id]?.running"
              :loading="pending[server.id] !== undefined"
              :aria-label="`${t('actions.stop')}: ${server.name}`"
              @click="onStop(server.id)"
            >
              <StopCircleIcon aria-hidden="true" /> {{ t('actions.stop') }}
            </Button>
            <Button v-else-if="statusOf(server.id) !== 'starting'" @click="router.push(`/server/${server.id}`)">
              {{ statusOf(server.id) === 'installing' ? t('servers.seeInstall') : t('servers.finishSetup') }}
            </Button>
            <ServerMenu :server-id="server.id" />
          </div>
        </div>
      </div>
    </li>
  </ul>

  <FarDevices />

  <!-- Other people's servers live in the panel: they need no account here. -->
  <section v-if="loaded && !loadError" class="panel mt-6 flex flex-wrap items-center gap-4">
    <div class="min-w-48 flex-1">
      <h2 class="panel-title">{{ t('shared.title') }}</h2>
      <p class="m-0 mt-1 text-secondary">{{ t('shared.text') }}</p>
    </div>
    <Button @click="run(() => openLink('shared'))">{{ t('shared.open') }} <ExternalIcon aria-hidden="true" /></Button>
  </section>
</template>

<style scoped>
.welcome-text {
  min-height: 11rem;
  padding: 1.5rem 1.75rem;
  /* Keeps the text readable over the art. */
  background: linear-gradient(90deg, rgb(15 20 36 / 0.88) 30%, rgb(15 20 36 / 0) 72%);
}
[dir='rtl'] .welcome-text {
  background: linear-gradient(-90deg, rgb(15 20 36 / 0.88) 30%, rgb(15 20 36 / 0) 72%);
}
.welcome-large {
  min-height: 24rem;
}
.card-icon {
  position: relative;
  display: inline-flex;
  align-self: flex-start;
  margin-top: -1.75rem;
  border-radius: 0.875rem;
  background: var(--surface-2);
  padding: 0.375rem;
}
.row-link::after {
  position: absolute;
  inset: 0;
  z-index: 0;
  border-radius: 1rem;
  content: '';
}
.row-link:focus-visible {
  outline: none;
}
.row-link:focus-visible::after {
  outline: 1px solid var(--color-brand);
  outline-offset: -1px;
}
</style>
