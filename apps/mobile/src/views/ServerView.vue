<script setup lang="ts">
import { Activity, Archive, ArrowLeft, Terminal, Users } from 'lucide-vue-next';
import { computed } from 'vue';

import { t } from '../i18n';
import { can, type Server } from '../link';
import { goHome, openTab, route, type Tab } from '../route';
import { statusOf } from '../status';
import BackupsTab from './BackupsTab.vue';
import ConsoleTab from './ConsoleTab.vue';
import PlayersTab from './PlayersTab.vue';
import StatusTab from './StatusTab.vue';

const props = defineProps<{ server: Server }>();
const LOOKS = {
  status: { icon: Activity, view: StatusTab },
  console: { icon: Terminal, view: ConsoleTab },
  players: { icon: Users, view: PlayersTab },
  backups: { icon: Archive, view: BackupsTab },
};
const tabs = computed<Tab[]>(() => (can('moderate') ? ['status', 'console', 'players', 'backups'] : ['status', 'players', 'backups']));
const tab = computed<Tab>(() => (tabs.value.includes(route.tab) ? route.tab : 'status'));
const status = computed(() => statusOf(props.server));
</script>

<template>
  <div class="whole">
    <header class="bar">
      <button type="button" class="icon" :aria-label="t('common.back')" @click="goHome"><ArrowLeft :size="22" aria-hidden="true" /></button>
      <div class="grow">
        <h1 class="name cut">{{ server.name }}</h1>
        <p class="row small soft state" aria-live="polite"><span class="dot" :class="status.look" /> {{ t(status.text) }}</p>
      </div>
    </header>
    <slot />
    <main class="content" :class="tab === 'console' ? 'still' : ''">
      <component :is="LOOKS[tab].view" :key="`${server.id}-${tab}`" :server="server" />
    </main>
    <nav class="tabs" :aria-label="server.name">
      <button v-for="one in tabs" :key="one" type="button" class="tab" :class="one === tab ? 'now' : ''" :aria-current="one === tab ? 'page' : undefined" @click="openTab(one)">
        <component :is="LOOKS[one].icon" :size="22" aria-hidden="true" />
        {{ t(`tab.${one}`) }}
      </button>
    </nav>
  </div>
</template>

<style scoped>
.whole {
  display: flex;
  flex-direction: column;
  height: 100dvh;
}
.bar {
  display: flex;
  align-items: center;
  gap: 0.25rem;
  width: 100%;
  max-width: 40rem;
  margin: 0 auto;
  padding: calc(0.375rem + env(safe-area-inset-top)) 1rem 0.5rem 0.375rem;
}
.name {
  font-size: 1.125rem;
}
.state {
  gap: 0.4rem;
}
.content {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  overscroll-behavior: contain;
}
.still {
  overflow: hidden;
}
.tabs {
  display: flex;
  border-top: 1px solid var(--line);
  background: var(--card);
  padding-bottom: env(safe-area-inset-bottom);
}
.tab {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 0.125rem;
  padding: 0.5rem 0.125rem;
  color: var(--soft);
  font-size: 0.75rem;
}
.tab svg {
  padding: 0;
}
.now {
  color: var(--strong);
}
.now svg {
  color: var(--brand);
}
</style>
