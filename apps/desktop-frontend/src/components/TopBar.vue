<script setup lang="ts">
import { ChevronLeftIcon, ChevronRightIcon, PanelLeftIcon, PlusIcon, BoxImportIcon, ServerStackIcon } from '@orbiont/assets';
import { computed, ref, watch, type Component } from 'vue';
import { RouterLink, useRoute, useRouter } from 'vue-router';

import type { ServerRecord } from '../api';
import { servers, states } from '../composables/servers';
import { menuLook, tabOf } from '../composables/serverTabs';
import { collapsed, windowButtons } from '../composables/shell';
import { t, tn } from '../i18n';
import { softwareIcon } from '../softwareIcons';
import FogatLogo from './FogatLogo.vue';

/** Bar over everything: it also moves the window. Adapted from Orbiont's status bar. */
const props = defineProps<{ server?: ServerRecord }>();
const route = useRoute();
const router = useRouter();

const can = ref({ back: false, forward: false });
watch(
  () => route.fullPath,
  () => {
    const state = window.history.state as { back?: unknown; forward?: unknown } | null;
    can.value = { back: Boolean(state?.back), forward: Boolean(state?.forward) };
  },
  { immediate: true, flush: 'post' },
);

interface Crumb {
  label: string;
  to?: string;
  icon?: Component;
  image?: string;
}
const crumbs = computed<Crumb[]>(() => {
  const list: Crumb[] = [{ label: t('nav.servers'), to: '/', icon: ServerStackIcon }];
  if (route.name === 'create') list.push({ label: t('nav.create'), icon: PlusIcon });
  if (route.name === 'import') list.push({ label: t('nav.import'), icon: BoxImportIcon });
  if (props.server) {
    const look = menuLook(tabOf(route.query.tab), props.server.kind);
    list.push({ label: props.server.name, to: `/server/${props.server.id}`, image: softwareIcon(props.server.kind) });
    if (states.value[props.server.id]?.installed) list.push({ label: t(look.label), icon: look.icon });
  }
  return list;
});

const running = computed(() => servers.value.filter((server) => states.value[server.id]?.running).length);
</script>

<template>
  <header data-tauri-drag-region class="flex h-12 shrink-0 select-none items-center gap-4 pr-4" :class="windowButtons ? 'pl-[88px]' : 'pl-4'">
    <div data-tauri-drag-region class="brand flex shrink-0 items-center" :class="{ 'brand-wide': !collapsed, 'brand-mac': windowButtons }">
      <RouterLink to="/" class="rounded-lg" :aria-label="`Fogat: ${t('nav.servers')}`"><FogatLogo :scale="2" /></RouterLink>
    </div>
    <div data-tauri-drag-region class="flex shrink-0 items-center gap-2">
      <button
        type="button"
        class="bar-button"
        :aria-label="collapsed ? t('nav.expand') : t('nav.collapse')"
        :title="collapsed ? t('nav.expand') : t('nav.collapse')"
        :aria-expanded="!collapsed"
        @click="collapsed = !collapsed"
      >
        <PanelLeftIcon class="flip size-icon-sm" aria-hidden="true" />
      </button>
      <button type="button" class="bar-button" :disabled="!can.back" :aria-label="t('nav.goBack')" :title="t('nav.goBack')" @click="router.back()">
        <ChevronLeftIcon class="flip size-icon-sm" aria-hidden="true" />
      </button>
      <button type="button" class="bar-button" :disabled="!can.forward" :aria-label="t('nav.goForward')" :title="t('nav.goForward')" @click="router.forward()">
        <ChevronRightIcon class="flip size-icon-sm" aria-hidden="true" />
      </button>
    </div>
    <nav data-tauri-drag-region class="min-w-0 flex-1" :aria-label="t('nav.path')">
      <ol data-tauri-drag-region class="m-0 flex min-w-0 list-none items-center gap-1.5 p-0">
        <li v-for="(crumb, index) in crumbs" :key="index" data-tauri-drag-region class="flex items-center gap-1.5" :class="crumb.image ? 'min-w-0' : 'shrink-0'">
          <ChevronRightIcon v-if="index" class="flip pointer-events-none size-icon-sm shrink-0" aria-hidden="true" />
          <component
            :is="index < crumbs.length - 1 && crumb.to ? RouterLink : 'span'"
            :to="index < crumbs.length - 1 ? crumb.to : undefined"
            :data-tauri-drag-region="index === crumbs.length - 1 ? '' : undefined"
            :aria-current="index === crumbs.length - 1 ? 'page' : undefined"
            class="flex min-w-0 items-center gap-1.5 rounded-md font-medium no-underline"
            :class="index === crumbs.length - 1 ? 'text-contrast' : 'text-primary hover:text-contrast'"
          >
            <img v-if="crumb.image" :src="crumb.image" alt="" class="pointer-events-none size-5 shrink-0 object-contain" />
            <component :is="crumb.icon" v-else-if="crumb.icon" class="pointer-events-none size-icon-sm shrink-0" aria-hidden="true" />
            <span class="pointer-events-none truncate" dir="auto">{{ crumb.label }}</span>
          </component>
        </li>
      </ol>
    </nav>
    <p v-if="running" data-tauri-drag-region class="m-0 flex shrink-0 items-center gap-2 text-sm font-semibold text-primary">
      <span class="size-2 rounded-full bg-green" aria-hidden="true" />
      <span class="pointer-events-none">{{ tn('servers.running', running) }}</span>
    </p>
  </header>
</template>

<style scoped>
/* The buttons after the logo start where the page does. */
.brand {
  transition: min-width 0.2s ease;
}
.brand-wide {
  min-width: calc(var(--sidebar) - 1rem);
}
.brand-wide.brand-mac {
  min-width: calc(var(--sidebar) - 88px);
}
/* The buttons of the window stay on the left, at the other end of the bar. */
[dir='rtl'] .brand-wide.brand-mac {
  min-width: calc(var(--sidebar) - 1rem);
}
.bar-button {
  display: inline-flex;
  width: 1.75rem;
  height: 1.75rem;
  align-items: center;
  justify-content: center;
  border: 1px solid var(--surface-5);
  border-radius: 0.5rem;
  background: transparent;
  padding: 0;
  color: var(--color-text-default);
  cursor: pointer;
  transition:
    background-color 0.12s,
    color 0.12s;
}
.bar-button:hover:not(:disabled) {
  background: var(--surface-4);
  color: var(--color-text-primary);
}
.bar-button:disabled {
  cursor: default;
  color: color-mix(in srgb, var(--color-text-default) 35%, transparent);
}
</style>
