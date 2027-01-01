<script setup lang="ts">
import { PlayIcon, StopCircleIcon } from '@orbiont/assets';
import { computed } from 'vue';
import { RouterLink, useRouter } from 'vue-router';

import { may } from '../composables/devices';
import { farServers, start, states, statusOf, stop } from '../composables/servers';
import { deviceOf } from '../farCalls';
import { t } from '../i18n';
import { softwareIcon } from '../softwareIcons';
import PixelBanner from './PixelBanner.vue';
import StatusBadge from './StatusBadge.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

/** The servers of another device, like the ones of this PC. */
const props = defineProps<{ device: number }>();
const router = useRouter();
const servers = computed(() => farServers.value.filter((one) => deviceOf(one.id) === props.device));

function playersText(id: number): string {
  const state = states.value[id];
  return state?.ready ? t('players.count', { online: state.players.length, max: state.maxPlayers ?? 20 }) : '';
}
</script>

<template>
  <ul class="m-0 grid list-none grid-cols-2 gap-4 p-0">
    <li v-for="server in servers" :key="server.id" class="banner-card">
      <div class="banner h-24"><PixelBanner :scene="server.kind" animated /></div>
      <div class="flex flex-1 flex-col p-4 pt-0">
        <span class="card-icon"><img :src="softwareIcon(server.kind)" alt="" class="size-10 object-contain" /></span>
        <h3 class="m-0 mt-2 truncate text-lg font-bold">
          <RouterLink :to="`/server/${server.id}`" class="row-link text-contrast no-underline" dir="auto">{{ server.name }}</RouterLink>
        </h3>
        <p class="m-0 text-sm text-secondary">{{ server.kind }} {{ server.version }}</p>
        <div class="mt-3 flex min-h-9 items-center gap-3">
          <div class="min-w-0 flex-1">
            <StatusBadge :status="statusOf(server.id)" />
            <p v-if="playersText(server.id)" class="m-0 ps-4 text-sm text-secondary">{{ playersText(server.id) }}</p>
          </div>
          <div class="relative flex shrink-0 gap-2">
            <Button
              v-if="statusOf(server.id) === 'stopped' && may(server.id, 'power')"
              type="colored"
              :disabled="states[server.id]?.busy"
              :aria-label="`${t('actions.start')}: ${server.name}`"
              @click="start(server.id)"
            >
              <PlayIcon aria-hidden="true" /> {{ t('actions.start') }}
            </Button>
            <Button
              v-else-if="states[server.id]?.running && may(server.id, 'power')"
              :loading="statusOf(server.id) === 'stopping'"
              :aria-label="`${t('actions.stop')}: ${server.name}`"
              @click="stop(server.id)"
            >
              <StopCircleIcon aria-hidden="true" /> {{ t('actions.stop') }}
            </Button>
            <Button v-else :aria-label="`${t('shared.open')}: ${server.name}`" @click="router.push(`/server/${server.id}`)">{{ t('shared.open') }}</Button>
          </div>
        </div>
      </div>
    </li>
  </ul>
</template>

<style scoped>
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
