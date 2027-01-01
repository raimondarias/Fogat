<script setup lang="ts">
import { Activity, Archive, ArrowLeft, Settings2, Terminal, Users } from 'lucide-vue-next';
import { computed, nextTick, ref } from 'vue';

import Dock from '../components/Dock.vue';
import Scene from '../components/Scene.vue';
import { rtl, t } from '../i18n';
import { can, link, may, type Server } from '../link';
import { buzz, calm, sideways, useKeyboard } from '../motion';
import { closePage, leaveServer, openTab, route, unsaved, type Tab } from '../route';
import { statusOf } from '../status';
import BackupsTab from './BackupsTab.vue';
import ConsoleTab from './ConsoleTab.vue';
import { pagesOf, pageTitle } from './manage/titles';
import ManageTab from './ManageTab.vue';
import PlayersTab from './PlayersTab.vue';
import StatusTab from './StatusTab.vue';

const props = defineProps<{ server: Server }>();
const LOOKS = {
  status: { icon: Activity, view: StatusTab },
  console: { icon: Terminal, view: ConsoleTab },
  players: { icon: Users, view: PlayersTab },
  backups: { icon: Archive, view: BackupsTab },
  manage: { icon: Settings2, view: ManageTab },
};
const tabs = computed<Tab[]>(() => {
  // Until it is installed there is nothing in the other ones.
  if (!props.server.installed && link.features >= 3) return ['status'];
  const { id } = props.server;
  const all: [Tab, boolean][] = [
    ['status', true],
    ['console', may(id, 'console')],
    ['players', true],
    // A phone that only looks still sees the list.
    ['backups', !link.guest || may(id, 'backups')],
    ['manage', link.guest ? pagesOf(props.server).length > 0 : can('admin')],
  ];
  return all.filter(([, shown]) => shown).map(([name]) => name);
});
const tab = computed<Tab>(() => (tabs.value.includes(route.tab) ? route.tab : 'status'));
/** One of the pages of the last tab. */
const page = computed(() => (tab.value === 'manage' && link.features && route.page && pagesOf(props.server).includes(route.page) ? route.page : null));
const status = computed(() => statusOf(props.server));
const items = computed(() =>
  tabs.value.map((id) => ({ id, icon: LOOKS[id].icon, label: t(`tab.${id}`), count: id === 'players' ? props.server.players.length : undefined })),
);
const typing = useKeyboard();

/** To which side the next tab comes in. */
const way = ref<'ahead' | 'behind'>('ahead');
const content = ref<HTMLElement>();
function go(to: Tab) {
  way.value = tabs.value.indexOf(to) > tabs.value.indexOf(tab.value) ? 'ahead' : 'behind';
  void openTab(to);
  void nextTick(() => content.value?.scrollTo(0, 0));
}

const slid = ref(0);
const sliding = ref(false);
const slide = sideways({
  move(dx) {
    if (page.value) return;
    const next = tabs.value[tabs.value.indexOf(tab.value) + (dx < 0 !== rtl.value ? 1 : -1)];
    sliding.value = true;
    // Harder to move when there is nothing on that side.
    slid.value = calm() ? 0 : dx * (next ? 0.55 : 0.14);
  },
  end(side) {
    [sliding.value, slid.value] = [false, 0];
    if (page.value) return;
    const next = side && tabs.value[tabs.value.indexOf(tab.value) + side];
    if (!next) return;
    buzz();
    go(next);
  },
});
</script>

<template>
  <div class="whole">
    <header class="bar" :class="tab === 'status' ? 'tall' : ''" :style="{ viewTransitionName: `server-${server.id}` }">
      <div class="scene" aria-hidden="true"><Scene :of="server.kind" :alive="server.running" /></div>
      <div class="who">
        <button type="button" class="icon back" :aria-label="t('common.back')" @click="page ? closePage() : leaveServer()"><ArrowLeft class="flip" :size="22" aria-hidden="true" /></button>
        <div class="grow">
          <h1 class="name cut" dir="auto">{{ (page && pageTitle(page, server)) || server.name }}</h1>
          <p class="row small soft state" aria-live="polite"><span class="dot" :class="status.look" /> <span class="cut">{{ page ? server.name : t(status.text) }}</span></p>
        </div>
      </div>
    </header>
    <slot />
    <main
      ref="content"
      class="content"
      :class="{ still: tab === 'console', sliding }"
      :style="slid ? { transform: `translateX(${slid}px)` } : undefined"
      @touchstart.passive="slide.touchstart"
      @touchmove.passive="slide.touchmove"
      @touchend.passive="slide.touchend"
      @touchcancel.passive="slide.touchcancel"
    >
      <Transition :name="way" mode="out-in">
        <component :is="LOOKS[tab].view" :key="`${server.id}-${tab}-${page}`" :server="server" :typing="typing" />
      </Transition>
    </main>
    <Dock :items="items" :now="tab" :label="server.name" :hidden="typing || unsaved || tabs.length < 2" :again="page !== null" @go="go" />
  </div>
</template>

<style scoped>
.whole {
  display: flex;
  flex-direction: column;
  height: 100dvh;
  overflow: hidden;
}
.bar {
  flex-shrink: 0;
  width: calc(100% - 2rem);
  max-width: 38rem;
  margin: calc(0.5rem + var(--safe-top)) auto 0.75rem;
  border: 1px solid var(--line);
  border-radius: 1.5rem;
  background: var(--card);
  overflow: hidden;
}
/* Only in the first tab: the others need the room. */
.scene {
  height: 0;
  opacity: 0;
  transition: height 0.42s var(--ease), opacity 0.3s;
}
.tall .scene {
  height: 6.5rem;
  opacity: 1;
}
/* A phone on its side has no room for it. */
@media (max-height: 30rem) {
  .tall .scene {
    height: 0;
  }
}
.who {
  display: flex;
  align-items: center;
  gap: 0.25rem;
  padding-block: 0.5rem;
  padding-inline: 0.375rem 1rem;
}
.back:active svg {
  translate: calc(var(--way) * -3px);
}
.back svg {
  transition: translate 0.3s var(--spring);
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
  overflow: hidden auto;
  overscroll-behavior: contain;
  touch-action: pan-y;
}
.content:not(.sliding) {
  transition: transform 0.4s var(--spring);
}
.content :deep(.page) {
  padding-bottom: calc(var(--dock) + 0.5rem);
}
.still {
  overflow: hidden;
}
</style>
