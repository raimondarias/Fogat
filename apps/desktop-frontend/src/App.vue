<script setup lang="ts">
import { listen } from '@tauri-apps/api/event';
import { BoxImportIcon, ChevronLeftIcon, PlusIcon, ServerStackIcon, SettingsIcon, SpinnerIcon } from '@orbiont/assets';
import { computed, onMounted, ref } from 'vue';
import { RouterLink, RouterView, useRoute } from 'vue-router';

import { errorMessage, forceExit, getSettings } from './api';
import { applySettings } from './applySettings';
import ConfirmDialog from './components/ConfirmDialog.vue';
import FogatLogo from './components/FogatLogo.vue';
import Notice from './components/Notice.vue';
import SettingsWindow from './components/SettingsWindow.vue';
import StatusBadge from './components/StatusBadge.vue';
import Toasts from './components/Toasts.vue';
import { confirm } from './composables/feedback';
import { modalOpen } from './composables/modal';
import { openSettings, settingsSection } from './composables/settingsWindow';
import { TAB_GROUPS, tabLook, tabOf } from './composables/serverTabs';
import { servers, startServerUpdates, states, statusOf } from './composables/servers';
import { t } from './i18n';
import { softwareIcon } from './softwareIcons';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

const route = useRoute();
/** Inside a server, the sidebar becomes its menu. */
const openServer = computed(() =>
  route.name === 'server-detail'
    ? servers.value.find((server) => server.id === Number(route.params.id))
    : undefined,
);
const openTab = computed(() => tabOf(route.query.tab));

const mainLinks = [
  { to: '/', label: 'nav.servers', icon: ServerStackIcon },
  { to: '/create', label: 'nav.create', icon: PlusIcon },
  { to: '/import', label: 'nav.import', icon: BoxImportIcon },
] as const;

const ready = ref(false);
const settingsError = ref('');
const closing = ref<'stopping' | 'slow' | null>(null);

async function loadSettings() {
  settingsError.value = '';
  try {
    applySettings(await getSettings());
  } catch (error) {
    settingsError.value = t('app.settingsError', { error: errorMessage(error) });
  } finally {
    ready.value = true;
  }
}

async function onForceExit() {
  const { confirmed } = await confirm({
    title: t('closing.forceTitle'),
    text: t('closing.forceText'),
    confirmLabel: t('closing.force'),
    danger: true,
  });
  if (confirmed) await forceExit();
}

onMounted(async () => {
  await loadSettings();
  void startServerUpdates();
  await listen<'stopping' | 'slow'>('app-closing', ({ payload }) => {
    closing.value = payload;
  });
});
</script>

<template>
  <div class="flex h-screen overflow-hidden bg-surface-1 text-primary" :inert="closing !== null || modalOpen">
    <aside class="flex w-60 shrink-0 flex-col border-0 border-r border-solid border-surface-5 bg-surface-2">
      <RouterLink to="/" class="logo-link mx-3 mb-3 mt-4 rounded-xl p-2 short:mb-1.5 short:mt-2.5"><FogatLogo /></RouterLink>
      <Transition name="menu" mode="out-in">
        <nav v-if="openServer" key="server" class="flex min-h-0 flex-1 flex-col" :aria-label="openServer.name">
          <div class="mx-3 flex items-center gap-2 rounded-2xl border border-solid border-surface-5 bg-surface-3 p-2 short:p-1.5">
            <RouterLink to="/" class="icon-button !w-6" :aria-label="t('nav.back')" :title="t('nav.back')">
              <ChevronLeftIcon class="size-5" aria-hidden="true" />
            </RouterLink>
            <img :src="softwareIcon(openServer.kind)" alt="" class="size-8 shrink-0 rounded-md object-contain" />
            <span class="min-w-0 flex-1 leading-tight">
              <span class="block truncate text-sm font-bold text-contrast" :title="openServer.name">{{ openServer.name }}</span>
              <StatusBadge :status="statusOf(openServer.id)" class="!gap-1.5 !text-xs text-secondary" />
            </span>
          </div>
          <div v-if="states[openServer.id]?.installed" class="min-h-0 flex-1 overflow-y-auto px-3 pb-2">
            <section v-for="group in TAB_GROUPS" :key="group.title" :aria-labelledby="group.title">
              <h2 :id="group.title" class="nav-heading">{{ t(group.title) }}</h2>
              <ul class="m-0 flex list-none flex-col gap-0.5 p-0">
                <li v-for="tab in group.tabs" :key="tab">
                  <RouterLink
                    :to="{ path: `/server/${openServer.id}`, query: { tab } }"
                    class="nav-link"
                    :class="tab === openTab ? 'nav-current' : ''"
                    :aria-current="tab === openTab ? 'page' : undefined"
                  >
                    <component :is="tabLook(tab, openServer.kind).icon" class="size-5 shrink-0" aria-hidden="true" />
                    <span class="min-w-0 flex-1 truncate">{{ t(tabLook(tab, openServer.kind).label) }}</span>
                    <span v-if="tab === 'players' && states[openServer.id]?.players.length" class="count">
                      {{ states[openServer.id]?.players.length }}
                    </span>
                  </RouterLink>
                </li>
              </ul>
            </section>
          </div>
        </nav>
        <nav v-else key="main" class="flex min-h-0 flex-1 flex-col px-3" :aria-label="t('nav.label')">
          <ul class="m-0 flex list-none flex-col gap-0.5 p-0">
            <li v-for="item in mainLinks" :key="item.to">
              <RouterLink
                :to="item.to"
                class="nav-link"
                :class="route.path === item.to ? 'nav-current' : ''"
              >
                <component :is="item.icon" class="size-5 shrink-0" aria-hidden="true" />
                {{ t(item.label) }}
              </RouterLink>
            </li>
          </ul>
          <template v-if="servers.length">
            <h2 id="nav-servers" class="nav-heading">{{ t('nav.list') }}</h2>
            <ul class="m-0 flex min-h-0 flex-1 list-none flex-col gap-0.5 overflow-y-auto p-0 pb-2" aria-labelledby="nav-servers">
              <li v-for="server in servers" :key="server.id">
                <RouterLink :to="`/server/${server.id}`" class="nav-link">
                  <img v-if="softwareIcon(server.kind)" :src="softwareIcon(server.kind)" alt="" class="size-5 shrink-0 rounded object-contain" />
                  <span class="min-w-0 flex-1 truncate" :title="server.name">{{ server.name }}</span>
                  <StatusBadge :status="statusOf(server.id)" dot-only />
                </RouterLink>
              </li>
            </ul>
          </template>
        </nav>
      </Transition>
      <div class="mt-auto border-0 border-t border-solid border-surface-5 p-3 short:py-2">
        <button type="button" class="nav-link" aria-haspopup="dialog" @click="openSettings()">
          <SettingsIcon class="size-5 shrink-0" aria-hidden="true" />
          {{ t('nav.settings') }}
        </button>
      </div>
    </aside>

    <main class="relative min-w-0 flex-1 overflow-y-scroll">
      <div class="mx-auto flex min-h-full max-w-5xl flex-col py-7 pl-8 pr-5 short:py-5">
        <Notice v-if="settingsError" kind="error" class="mb-6">
          {{ settingsError }}
          <template #actions>
            <Button @click="loadSettings">{{ t('common.retry') }}</Button>
          </template>
        </Notice>
        <RouterView v-if="ready" v-slot="{ Component }">
          <Transition name="page" mode="out-in">
            <!-- Pages have several roots; the wrapper is what moves. -->
            <div :key="route.path" class="flex flex-1 flex-col">
              <component :is="Component" />
            </div>
          </Transition>
        </RouterView>
      </div>
    </main>
  </div>

  <div
    v-if="closing"
    class="fixed inset-0 z-40 flex items-center justify-center bg-surface-1 p-8 text-center text-primary"
    role="alertdialog"
    aria-labelledby="closing-title"
  >
    <div class="max-w-md">
      <SpinnerIcon class="mx-auto size-8 animate-spin text-brand" aria-hidden="true" />
      <h1 id="closing-title" class="m-0 mt-4 text-xl font-bold text-contrast">{{ t('closing.title') }}</h1>
      <p class="m-0 mt-2 leading-relaxed" aria-live="polite">
        {{ closing === 'slow' ? t('closing.slow') : t('closing.text') }}
      </p>
      <Button v-if="closing === 'slow'" type="outlined" color="red" class="mt-6" @click="onForceExit">
        {{ t('closing.force') }}
      </Button>
    </div>
  </div>

  <SettingsWindow v-if="settingsSection" />
  <Toasts />
  <ConfirmDialog />
</template>

<style scoped>
.logo-link {
  align-self: flex-start;
}
.count {
  border-radius: 999px;
  background: var(--surface-5);
  padding: 0 0.45rem;
  font-size: 0.75rem;
  line-height: 1.25rem;
  color: var(--color-text-primary);
}
.nav-current .count {
  background: color-mix(in srgb, var(--color-accent-contrast) 18%, transparent);
  color: inherit;
}
.menu-enter-active,
.menu-leave-active {
  transition:
    opacity 0.12s,
    transform 0.16s ease-out;
}
.menu-enter-from {
  opacity: 0;
  transform: translateX(10px);
}
.menu-leave-to {
  opacity: 0;
  transform: translateX(-10px);
}
</style>
