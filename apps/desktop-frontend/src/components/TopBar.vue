<script setup lang="ts">
import { ChevronLeftIcon, ChevronRightIcon, PanelLeftIcon, PlusIcon, BoxImportIcon, ServerStackIcon } from '@orbiont/assets';
import { computed, ref, watch, type Component } from 'vue';
import { RouterLink, useRoute, useRouter } from 'vue-router';

import type { ServerRecord } from '../api';
import { servers, states } from '../composables/servers';
import { menuLook, tabOf } from '../composables/serverTabs';
import { collapsed, drawer, narrow, windowButtons } from '../composables/shell';
import { t, tn } from '../i18n';
import { softwareIcon } from '../softwareIcons';
import FogatLogo from './FogatLogo.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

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
    <div data-tauri-drag-region class="brand flex shrink-0 items-center max-md:hidden" :class="{ 'brand-wide': !collapsed, 'brand-mac': windowButtons }">
      <RouterLink to="/" class="rounded-lg" :aria-label="`Fogat: ${t('nav.servers')}`"><FogatLogo :scale="2" /></RouterLink>
    </div>
    <div data-tauri-drag-region class="flex shrink-0 items-center gap-2">
      <Button
        icon-only
        size="sm"
        :aria-label="collapsed || narrow ? t('nav.expand') : t('nav.collapse')"
        :title="collapsed || narrow ? t('nav.expand') : t('nav.collapse')"
        :aria-expanded="narrow ? drawer : !collapsed"
        aria-controls="sidebar"
        @click="narrow ? (drawer = !drawer) : (collapsed = !collapsed)"
      >
        <PanelLeftIcon class="flip size-icon-sm" aria-hidden="true" />
      </Button>
      <Button icon-only size="sm" :disabled="!can.back" :aria-label="t('nav.goBack')" :title="t('nav.goBack')" @click="router.back()">
        <ChevronLeftIcon class="flip size-icon-sm" aria-hidden="true" />
      </Button>
      <Button v-if="!narrow" icon-only size="sm" :disabled="!can.forward" :aria-label="t('nav.goForward')" :title="t('nav.goForward')" @click="router.forward()">
        <ChevronRightIcon class="flip size-icon-sm" aria-hidden="true" />
      </Button>
    </div>
    <nav data-tauri-drag-region class="min-w-0 flex-1" :aria-label="t('nav.path')">
      <ol data-tauri-drag-region class="m-0 flex min-w-0 list-none items-center gap-1.5 p-0">
        <li v-for="(crumb, index) in crumbs" :key="index" data-tauri-drag-region class="flex items-center gap-1.5" :class="[crumb.image ? 'min-w-0' : 'shrink-0', index < crumbs.length - 1 ? 'max-md:hidden' : '']">
          <ChevronRightIcon v-if="index && !narrow" class="flip pointer-events-none size-icon-sm shrink-0" aria-hidden="true" />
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
    <p v-if="running && !narrow" data-tauri-drag-region class="m-0 flex shrink-0 items-center gap-2 text-sm font-semibold text-primary">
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
</style>
