<script setup lang="ts">
import { listen } from '@tauri-apps/api/event';
import {
  BoxImportIcon,
  DownloadIcon,
  MessageIcon,
  PlusIcon,
  ServerStackIcon,
  SettingsIcon,
  SlidersHorizontalIcon,
  SparklesIcon,
  SpinnerIcon,
} from '@orbiont/assets';
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { RouterLink, RouterView, useRoute, useRouter } from 'vue-router';

import { discordTexts, errorMessage, forceExit, getSettings } from './api';
import { applySettings, rememberedLocale } from './applySettings';
import BuilderScene from './components/BuilderScene.vue';
import CloseWindow from './components/CloseWindow.vue';
import ConfirmDialog from './components/ConfirmDialog.vue';
import FeedbackWindow from './components/FeedbackWindow.vue';
import Notice from './components/Notice.vue';
import PhoneAsking from './components/PhoneAsking.vue';
import ServerSwitcher from './components/ServerSwitcher.vue';
import SettingsWindow from './components/SettingsWindow.vue';
import StatusBadge from './components/StatusBadge.vue';
import Toasts from './components/Toasts.vue';
import TopBar from './components/TopBar.vue';
import WelcomeTour from './components/WelcomeTour.vue';
import XeroHostBanner from './components/XeroHostBanner.vue';
import { calm } from './composables/appearance';
import { confirm } from './composables/feedback';
import { modalOpen } from './composables/modal';
import { openSettings, settingsSection } from './composables/settingsWindow';
import { TAB_GROUPS, menuLook, menuOf, tabOf } from './composables/serverTabs';
import { loadError, refreshServers, servers, startServerUpdates, states, statusOf } from './composables/servers';
import { collapsed, watchWindowButtons } from './composables/shell';
import { newVersion, watchUpdates } from './composables/updates';
import { applyTourSettings, autoStartWelcomeTour, simpleMode, toggleSimpleMode } from './composables/welcomeTour';
import { locale, setLocale, t } from './i18n';
import { finishLoading, loadingAt } from './loading';
import { softwareIcon } from './softwareIcons';
import { isTabVisible, visibleTabGroups as filterTabGroups } from './welcomeTour';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

const route = useRoute();
const router = useRouter();
/** Inside a server, the sidebar becomes its menu. */
const openServer = computed(() =>
  route.name === 'server-detail'
    ? servers.value.find((server) => server.id === Number(route.params.id))
    : undefined,
);
const openTab = computed(() => menuOf(tabOf(route.query.tab)));

const mainLinks = [
  { to: '/', label: 'nav.servers', icon: ServerStackIcon, tour: 'nav-servers' },
  { to: '/create', label: 'nav.create', icon: PlusIcon, tour: 'nav-create' },
  { to: '/import', label: 'nav.import', icon: BoxImportIcon, tour: 'nav-import' },
] as const;
const sidebarGroups = computed(() => filterTabGroups(TAB_GROUPS, simpleMode.value));
const simpleToggleLabel = computed(() => t(simpleMode.value ? 'nav.showAllOptions' : 'settings.simpleMode'));

const ready = ref(false);
const loadingDone = ref(false);
const feedbackOpen = ref(false);
const settingsError = ref('');
const closing = ref<'stopping' | 'slow' | null>(null);
/** The window was closed with servers on, and what to do is being asked. */
const askingClose = ref(false);

function onClosing(state: 'ask' | 'stopping' | 'slow' | 'open') {
  askingClose.value = state === 'ask';
  if (state !== 'ask') closing.value = state === 'open' ? null : state;
}

autoStartWelcomeTour(
  ready,
  loadingDone,
  () => closing.value !== null || askingClose.value || Boolean(settingsError.value) || Boolean(loadError.value),
);

// A hidden section in simple mode goes back to the console.
watch(
  [simpleMode, () => route.fullPath],
  () => {
    if (!simpleMode.value || route.name !== 'server-detail') return;
    if (isTabVisible(tabOf(route.query.tab), true)) return;
    void router.replace({ path: route.path, query: { ...route.query, tab: 'console' } });
  },
  { immediate: true },
);

// Lets the stylesheet hide the advanced configuration tabs of a server.
watch(
  simpleMode,
  (on) => document.documentElement.toggleAttribute('data-simple', on),
  { immediate: true },
);

// With only one tab on screen, arrows must not move to a hidden one.
function isConfigTablist(target: EventTarget | null): boolean {
  return target instanceof Element && target.closest("section[aria-labelledby^='section-'] > [role='tablist']") !== null;
}
function onSimpleKeydown(event: KeyboardEvent): void {
  if (!simpleMode.value) return;
  if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) return;
  if (!isConfigTablist(document.activeElement)) return;
  event.preventDefault();
  event.stopPropagation();
}

/** The core writes to Discord by itself, in the language of the app. */
function sendDiscordTexts() {
  void discordTexts({
    started: t('discordNotices.message.started'),
    stopped: t('discordNotices.message.stopped'),
    crashed: t('discordNotices.message.crashed'),
    restarting: t('discordNotices.message.restarting'),
    gaveUp: t('discordNotices.message.gaveUp'),
    joined: t('discordNotices.message.joined'),
    left: t('discordNotices.message.left'),
    test: t('discordNotices.message.test'),
  }).catch(() => {});
}
watch(locale, sendDiscordTexts);

async function loadSettings() {
  settingsError.value = '';
  try {
    const settings = await getSettings();
    applyTourSettings(settings);
    await applySettings(settings);
    sendDiscordTexts();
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
  // The window may have been shown again meanwhile.
  if (confirmed && closing.value) await forceExit();
}

onMounted(async () => {
  window.addEventListener('keydown', onSimpleKeydown, true);
  // Before anything slow: the window can be closed while it is loading.
  void listen<Parameters<typeof onClosing>[0]>('app-closing', ({ payload }) => onClosing(payload));
  await setLocale(rememberedLocale());
  loadingAt(50, t('loading.settings'));
  await loadSettings();
  loadingAt(75, t('loading.servers'), calm.value);
  // The page is shown with its servers in it; a slow disk does not hold it.
  await Promise.race([refreshServers(), new Promise((resolve) => setTimeout(resolve, 5000))]);
  void finishLoading(t('loading.ready'), calm.value).then(() => {
    loadingDone.value = true;
  });
  void startServerUpdates();
  void watchWindowButtons();
  void watchUpdates();
});

onBeforeUnmount(() => {
  window.removeEventListener('keydown', onSimpleKeydown, true);
});
</script>

<template>
  <!-- The frame is Orbiont's: bar and sidebar in one tone, and the page over them. -->
  <div class="frame flex h-screen flex-col overflow-hidden bg-surface-3 text-primary" :class="collapsed ? 'frame-narrow' : ''" :inert="closing !== null || modalOpen">
    <TopBar :server="openServer" />
    <div class="flex min-h-0 flex-1">
      <aside class="sidebar flex shrink-0 flex-col p-2 pt-0" :class="collapsed ? 'nav-narrow' : ''" :style="{ '--nav-links': newVersion ? 13 : 12 }">
        <Transition name="menu" mode="out-in">
          <nav v-if="openServer" key="server" class="flex min-h-0 flex-1 flex-col" :aria-label="openServer.name">
            <ServerSwitcher :server="openServer" :compact="collapsed" class="mb-1 mt-2 short:mt-0" />
            <div v-if="states[openServer.id]?.installed" class="min-h-0 overflow-y-auto">
              <section
                v-for="group in sidebarGroups"
                :key="group.id"
                :aria-labelledby="group.title ? group.id : undefined"
                :aria-label="group.title ? undefined : t(group.label)"
              >
                <h2 v-if="group.title" :id="group.id" class="nav-heading">{{ t(group.title) }}</h2>
                <ul class="m-0 flex list-none flex-col gap-0.5 p-0">
                  <li v-for="tab in group.tabs" :key="tab">
                    <RouterLink
                      :to="{ path: `/server/${openServer.id}`, query: { tab } }"
                      class="nav-link"
                      :class="tab === openTab ? 'nav-current' : ''"
                      :aria-current="tab === openTab ? 'page' : undefined"
                      :data-tour="`tab-${tab}`"
                      :title="collapsed ? t(menuLook(tab, openServer.kind).label) : undefined"
                    >
                      <component :is="menuLook(tab, openServer.kind).icon" class="size-icon shrink-0" aria-hidden="true" />
                      <span :class="collapsed ? 'sr-only' : 'min-w-0 flex-1 truncate'">{{ t(menuLook(tab, openServer.kind).label) }}</span>
                      <span v-if="!collapsed && tab === 'players' && states[openServer.id]?.players.length" class="count">
                        {{ states[openServer.id]?.players.length }}
                      </span>
                    </RouterLink>
                  </li>
                </ul>
              </section>
            </div>
            <BuilderScene v-if="!collapsed" />
          </nav>
          <nav v-else key="main" class="flex min-h-0 flex-1 flex-col pt-2" :aria-label="t('nav.label')">
            <ul class="m-0 flex list-none flex-col gap-1 p-0">
              <li v-for="item in mainLinks" :key="item.to">
                <RouterLink
                  :to="item.to"
                  class="nav-link"
                  :class="route.path === item.to ? 'nav-current' : ''"
                  :data-tour="item.tour"
                  :title="collapsed ? t(item.label) : undefined"
                >
                  <component :is="item.icon" class="size-icon shrink-0" aria-hidden="true" />
                  <span :class="collapsed ? 'sr-only' : ''">{{ t(item.label) }}</span>
                </RouterLink>
              </li>
            </ul>
            <template v-if="servers.length">
              <h2 id="nav-servers" class="nav-heading">{{ t('nav.list') }}</h2>
              <ul class="m-0 flex min-h-0 flex-1 list-none flex-col gap-1 overflow-y-auto p-0 pb-2" aria-labelledby="nav-servers">
                <li v-for="server in servers" :key="server.id">
                  <RouterLink :to="`/server/${server.id}`" class="nav-link" :title="server.name">
                    <img :src="softwareIcon(server.kind)" alt="" class="size-icon shrink-0 object-contain" />
                    <span :class="collapsed ? 'sr-only' : 'min-w-0 flex-1 truncate'" dir="auto">{{ server.name }}</span>
                    <StatusBadge :status="statusOf(server.id)" dot-only :class="collapsed ? 'absolute bottom-1.5 end-2' : ''" />
                  </RouterLink>
                </li>
              </ul>
            </template>
          </nav>
        </Transition>
        <XeroHostBanner v-if="!openServer" :compact="collapsed" class="mb-2 mt-auto shrink-0" />
        <div class="border-0 border-t border-solid border-surface-5 pt-2">
          <button v-if="newVersion" type="button" class="nav-link mb-1" aria-haspopup="dialog" :title="collapsed ? t('updates.available', { version: newVersion.version }) : undefined" @click="openSettings('about')">
            <DownloadIcon class="size-icon shrink-0 text-brand" aria-hidden="true" />
            <span :class="collapsed ? 'sr-only' : 'min-w-0 flex-1 truncate'">{{ t('updates.available', { version: newVersion.version }) }}</span>
          </button>
          <button
            type="button"
            class="nav-link mb-1"
            data-tour="simple-toggle"
            :title="simpleToggleLabel"
            :aria-label="simpleToggleLabel"
            @click="toggleSimpleMode"
          >
            <component :is="simpleMode ? SlidersHorizontalIcon : SparklesIcon" class="size-icon shrink-0" aria-hidden="true" />
            <span :class="collapsed ? 'sr-only' : 'min-w-0 flex-1 truncate'">{{ simpleToggleLabel }}</span>
          </button>
          <!-- Folded, the two are one above the other. -->
          <div class="flex gap-1" :class="collapsed ? 'flex-col' : ''">
            <button v-if="collapsed" type="button" class="nav-link" aria-haspopup="dialog" :title="t('feedback.title')" :aria-label="t('feedback.title')" @click="feedbackOpen = true">
              <MessageIcon class="size-icon shrink-0" aria-hidden="true" />
            </button>
            <button type="button" class="nav-link min-w-0" data-tour="nav-settings" :class="collapsed ? '' : 'flex-1'" aria-haspopup="dialog" :title="collapsed ? t('nav.settings') : undefined" @click="openSettings()">
              <SettingsIcon class="size-icon shrink-0" aria-hidden="true" />
              <span :class="collapsed ? 'sr-only' : ''">{{ t('nav.settings') }}</span>
            </button>
            <button v-if="!collapsed" type="button" class="nav-link !w-auto aspect-square shrink-0 justify-center !px-0" aria-haspopup="dialog" :title="t('feedback.title')" :aria-label="t('feedback.title')" @click="feedbackOpen = true">
              <MessageIcon class="size-icon shrink-0" aria-hidden="true" />
            </button>
          </div>
        </div>
      </aside>

      <div class="page-frame min-w-0 flex-1 overflow-hidden bg-surface-1">
        <main class="relative h-full overflow-y-scroll">
          <div class="mx-auto flex min-h-full max-w-6xl flex-col py-6 ps-7 pe-4 short:py-4">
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
    </div>
  </div>

  <div
    v-if="closing"
    data-tauri-drag-region
    class="fixed inset-0 z-40 flex items-center justify-center bg-surface-1 p-8 text-center text-primary"
    role="alertdialog"
    aria-labelledby="closing-title"
  >
    <div class="max-w-md">
      <SpinnerIcon class="mx-auto size-[36px] animate-spin text-brand" aria-hidden="true" />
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
  <FeedbackWindow v-if="feedbackOpen" @close="feedbackOpen = false" />
  <PhoneAsking />
  <CloseWindow v-if="askingClose" @close="askingClose = false" />
  <WelcomeTour />
  <Toasts />
  <ConfirmDialog />
</template>

<style scoped>
.frame-narrow {
  --sidebar: 4rem;
}
.sidebar {
  width: var(--sidebar);
  transition: width 0.2s ease;
}
.page-frame {
  border: solid var(--surface-5);
  border-width: 1px 0 0;
  border-inline-start-width: 1px;
  border-start-start-radius: 1.25rem;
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
  background: color-mix(in srgb, var(--color-text-primary) 16%, transparent);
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
  transform: translateX(calc(var(--way) * 10px));
}
.menu-leave-to {
  opacity: 0;
  transform: translateX(calc(var(--way) * -10px));
}
</style>
