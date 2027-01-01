<script setup lang="ts">
import { CheckIcon, ChevronDownIcon, PlusIcon, ServerStackIcon } from '@orbiont/assets';
import { useRouter } from 'vue-router';

import type { ServerRecord } from '../api';
import { openCreate } from '../composables/createWindow';
import { useMenu } from '../composables/menu';
import { farServers, servers, statusOf } from '../composables/servers';
import { t } from '../i18n';
import { softwareIcon } from '../softwareIcons';
import StatusBadge from './StatusBadge.vue';

/** The open server, and a menu to go to another. After Orbiont's edition selector. */
defineProps<{ server: ServerRecord; compact: boolean }>();
const router = useRouter();
const { root, panel, open, style, toggle, close, onKeydown } = useMenu({ maxHeight: 420 });

function create() {
  close();
  openCreate();
}
function go(to: string) {
  close();
  void router.push(to);
}
</script>

<template>
  <div ref="root">
    <button
      type="button"
      class="switcher"
      :class="compact ? 'justify-center !px-0' : ''"
      aria-haspopup="menu"
      :aria-expanded="open"
      :title="compact ? server.name : undefined"
      @click.stop="toggle"
    >
      <span class="sr-only">{{ t('nav.switch') }}:<template v-if="compact"> {{ server.name }}</template></span>
      <span class="relative flex shrink-0">
        <img :src="softwareIcon(server.kind)" alt="" class="size-8 object-contain" />
        <StatusBadge v-if="compact" :status="statusOf(server.id)" dot-only class="absolute -bottom-0.5 -end-0.5 rounded-full border-2 border-solid border-surface-3" />
      </span>
      <template v-if="!compact">
        <span class="min-w-0 flex-1">
          <span class="block truncate text-[0.9375rem] font-bold leading-5 text-contrast" dir="auto">{{ server.name }}</span>
          <StatusBadge :status="statusOf(server.id)" class="!gap-1.5 !text-[0.8125rem] leading-4 text-secondary" />
        </span>
        <ChevronDownIcon class="size-icon-sm shrink-0 transition-transform duration-150" :class="open ? 'rotate-180' : ''" aria-hidden="true" />
      </template>
    </button>
    <Teleport to="body">
      <Transition name="unfold">
        <div
          v-if="open"
          ref="panel"
          role="menu"
          :aria-label="t('nav.switch')"
          class="fixed z-50 w-72 overflow-y-auto rounded-[14px] border border-solid border-surface-5 bg-surface-4 p-1.5 text-contrast shadow-2xl"
          :style="style"
          @keydown="onKeydown"
        >
          <button type="button" role="menuitem" tabindex="-1" class="menu-item" @click="go('/')">
            <ServerStackIcon class="size-icon shrink-0" aria-hidden="true" /> {{ t('nav.servers') }}
          </button>
          <div role="separator" class="mx-2 my-1.5 h-px bg-surface-5" />
          <button
            v-for="other in [...servers, ...farServers]"
            :key="other.id"
            type="button"
            role="menuitemradio"
            :aria-checked="other.id === server.id"
            tabindex="-1"
            class="menu-item"
            @click="go(`/server/${other.id}`)"
          >
            <img :src="softwareIcon(other.kind)" alt="" class="size-icon shrink-0 object-contain" />
            <span class="min-w-0 flex-1 truncate" dir="auto">{{ other.name }}</span>
            <CheckIcon v-if="other.id === server.id" class="size-icon-sm shrink-0" aria-hidden="true" />
            <StatusBadge :status="statusOf(other.id)" dot-only />
          </button>
          <div role="separator" class="mx-2 my-1.5 h-px bg-surface-5" />
          <button type="button" role="menuitem" tabindex="-1" class="menu-item" @click="create">
            <PlusIcon class="size-icon shrink-0" aria-hidden="true" /> {{ t('nav.create') }}
          </button>
        </div>
      </Transition>
    </Teleport>
  </div>
</template>

<style scoped>
.switcher {
  display: flex;
  width: 100%;
  height: 3.5rem;
  align-items: center;
  gap: 0.625rem;
  border: 1px solid var(--surface-5);
  border-radius: 0.875rem;
  background: transparent;
  padding: 0 0.625rem;
  color: var(--color-text-default);
  font: inherit;
  text-align: start;
  cursor: pointer;
  transition: background-color 0.12s;
}
.switcher:hover,
.switcher[aria-expanded='true'] {
  background: var(--surface-4);
}
</style>
