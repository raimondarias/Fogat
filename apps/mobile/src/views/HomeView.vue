<script setup lang="ts">
import { BatteryWarning, BellRing, ChevronsUpDown, Play, Plus, Server as ServerIcon, Settings, UserPlus, Users, X } from 'lucide-vue-next';
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';

import { pending } from '../account';
import Installing from '../components/Installing.vue';
import Logo from '../components/Logo.vue';
import Scene from '../components/Scene.vue';
import { run } from '../feedback';
import { t } from '../i18n';
import { ask, askBattery, batteryIsFree, can, HERE, link, may, type Server } from '../link';
import { buzz } from '../motion';
import { push, turnOn } from '../push';
import { openServer } from '../route';
import { statusOf } from '../status';
import CreateSheet from './CreateSheet.vue';

defineEmits<{ settings: []; pcs: []; shared: [] }>();

const KEY = `fogat-notices-later-${link.room}`;
const later = ref(localStorage.getItem(KEY) === '1');
function notNow() {
  later.value = true;
  localStorage.setItem(KEY, '1');
}

/** Android would close the servers of this phone. It changes outside the app. */
const saving = ref(false);
async function lookAtBattery() {
  if (!document.hidden) saving.value = link.room === HERE && !(await batteryIsFree().catch(() => true));
}
onMounted(() => document.addEventListener('visibilitychange', lookAtBattery));
onBeforeUnmount(() => document.removeEventListener('visibilitychange', lookAtBattery));
watch(() => link.room, lookAtBattery, { immediate: true });

const on = computed(() => link.servers?.filter((s) => s.running).length ?? 0);
const playing = computed(() => link.servers?.reduce((sum, s) => sum + s.players.length, 0) ?? 0);

const creatable = computed(() => link.features >= 3 && can('admin'));
const creating = ref(false);
/** The one just created: it opens as soon as the PC lists it. */
const born = ref<number | null>(null);
watch(
  () => link.servers?.some((s) => s.id === born.value),
  (there) => {
    if (!there || born.value === null) return;
    openServer(born.value);
    born.value = null;
  },
);
function created(id: number) {
  creating.value = false;
  born.value = id;
}

const starting = ref<number | null>(null);
const canStart = (s: Server) => may(s.id, 'power') && s.installed && s.eula && !s.running;
async function start(server: Server) {
  buzz(14);
  starting.value = server.id;
  await run(() => ask({ do: 'power', server: server.id, action: 'start' }));
  starting.value = null;
}
</script>

<template>
  <header class="top">
    <Logo :scale="2" />
    <button type="button" class="icon gear" :aria-label="t('settings.title')" @click="$emit('settings')"><Settings :size="22" aria-hidden="true" /></button>
  </header>
  <main class="page stack arrive">
    <div class="head">
      <h1>
        <button type="button" class="pc" @click="$emit('pcs')">
          <span class="cut" dir="auto">{{ link.room === HERE ? t('pcs.here') : link.guest ? t('guest.servers', { name: link.pc }) : link.pc }}</span>
          <ChevronsUpDown :size="20" class="soft" aria-hidden="true" />
          <span class="sr">{{ t('pcs.change') }}</span>
        </button>
      </h1>
      <p v-if="link.servers?.length" class="row sums">
        <span class="sum"><ServerIcon :size="16" aria-hidden="true" /> {{ on }}/{{ link.servers.length }}<span class="sr"> {{ t('status.running') }}</span></span>
        <span class="sum"><Users :size="16" aria-hidden="true" /> {{ playing }}<span class="sr"> {{ t('tab.players') }}</span></span>
      </p>
    </div>
    <slot />
    <button v-if="pending()" type="button" class="card row invited" @click="$emit('shared')">
      <UserPlus :size="22" class="mark" aria-hidden="true" /><span class="grow">{{ t('shared.new', { count: pending() }) }}</span><span class="button">{{ t('shared.see') }}</span>
    </button>
    <Transition name="fade">
      <section v-if="!link.guest && link.room !== HERE && push === 'off' && !later && link.phase === 'online'" class="card row">
        <BellRing :size="22" class="bell" aria-hidden="true" />
        <div class="grow stack ask">
          <p>{{ t('notices.offer') }}</p>
          <div><button type="button" class="button" @click="run(turnOn)">{{ t('notices.turnOn') }}</button></div>
        </div>
        <button type="button" class="icon close" :aria-label="t('common.notNow')" @click="notNow"><X :size="20" aria-hidden="true" /></button>
      </section>
    </Transition>
    <Transition name="fade">
      <section v-if="saving && !later && link.servers?.length" class="card row">
        <BatteryWarning :size="22" class="bell still" aria-hidden="true" />
        <div class="grow stack ask">
          <p>{{ t('battery.offer') }}</p>
          <div><button type="button" class="button" @click="run(askBattery)">{{ t('battery.allow') }}</button></div>
        </div>
        <button type="button" class="icon close" :aria-label="t('common.notNow')" @click="notNow"><X :size="20" aria-hidden="true" /></button>
      </section>
    </Transition>
    <ul v-if="link.servers?.length" class="stack servers arrive">
      <li v-for="server in link.servers" :key="server.id" class="server" :style="{ viewTransitionName: `server-${server.id}` }">
        <div class="scene"><Scene :of="server.kind" :alive="server.running" /></div>
        <div class="row below">
          <span class="grow">
            <button type="button" class="name cut" @click="openServer(server.id)" dir="auto">{{ server.name }}</button>
            <span class="soft small line"><span class="dot" :class="statusOf(server).look" /> <span class="cut">{{ t(statusOf(server).text) }} · {{ server.kind }} {{ server.version }}</span></span>
          </span>
          <span v-if="server.ready" class="people"><Users :size="16" aria-hidden="true" /> {{ server.players.length }}<template v-if="server.maxPlayers">/{{ server.maxPlayers }}</template><span class="sr"> {{ t('tab.players') }}</span></span>
          <button v-else-if="canStart(server)" type="button" class="button main go" :aria-label="`${t('power.start')}: ${server.name}`" :disabled="link.phase !== 'online' || server.busy || starting !== null" @click="start(server)">
            <Play :size="20" fill="currentColor" aria-hidden="true" />
          </button>
        </div>
        <Installing v-if="!server.installed && server.busy && link.features >= 3" class="installing" :progress="server.progress" />
      </li>
    </ul>
    <p v-else-if="link.servers" class="card soft">{{ t(link.guest ? 'guest.empty' : creatable ? 'home.emptyHere' : 'home.empty') }}</p>
    <template v-else-if="link.phase === 'connecting'">
      <div v-for="n in 2" :key="n" class="ghost" style="height: 9.5rem" />
    </template>
    <button v-if="link.servers && creatable" type="button" class="button main wide" :disabled="link.phase !== 'online'" @click="creating = true">
      <Plus :size="20" aria-hidden="true" />{{ t('home.create') }}
    </button>
    <Transition name="sheet" appear>
      <CreateSheet v-if="creating" @created="created" @close="creating = false" />
    </Transition>
  </main>
</template>

<style scoped>
.top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  max-width: 40rem;
  margin: 0 auto;
  padding-block: calc(0.5rem + env(safe-area-inset-top)) 0.25rem;
  padding-inline: 1rem 0.5rem;
}
.gear svg {
  transition: transform 0.6s var(--spring);
}
.gear:active svg {
  transform: rotate(60deg);
}
.pc {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  max-width: 100%;
  min-height: 2.75rem;
  color: inherit;
  font: inherit;
  text-align: start;
}
.invited {
  width: 100%;
  text-align: start;
}
.invited .mark {
  color: var(--brand);
}
.sums {
  gap: 0.5rem;
}
.sum,
.people {
  display: inline-flex;
  align-items: center;
  gap: 0.375rem;
  padding: 0.25rem 0.625rem;
  border-radius: 1rem;
  background: var(--raised);
  color: var(--text);
  font-size: 0.875rem;
  font-variant-numeric: tabular-nums;
}
.servers {
  gap: 1rem;
}
.server {
  position: relative;
  border: 1px solid var(--line);
  border-radius: 1.5rem;
  background: var(--card);
  overflow: hidden;
  transition: transform 0.4s var(--spring);
}
.server:has(.name:active) {
  transform: scale(0.97);
  transition-duration: 0.1s;
}
.scene {
  height: 5.5rem;
}
.below {
  min-height: 4.5rem;
  padding-block: 0.75rem 0.875rem;
  padding-inline: 1rem 0.875rem;
}
.name {
  display: block;
  max-width: 100%;
  color: var(--strong);
  font-weight: 600;
  font-size: 1.125rem;
  text-align: start;
}
/* The whole card opens it. */
.name::after {
  content: '';
  position: absolute;
  inset: 0;
  border-radius: inherit;
}
.name:focus-visible {
  outline: none;
}
.server:has(.name:focus-visible) {
  outline: 2px solid var(--brand);
  outline-offset: 2px;
}
.line {
  display: flex;
  align-items: center;
  gap: 0.4rem;
  margin-top: 0.125rem;
}
.installing {
  padding: 0 1rem 0.875rem;
}
.go {
  position: relative;
  width: 3rem;
  padding: 0;
  border-radius: 50%;
}
.bell {
  color: var(--brand);
  align-self: flex-start;
  transform-origin: 50% 10%;
  animation: ring 1.2s 0.6s ease-in-out;
}
.still {
  animation: none;
}
@keyframes ring {
  20%,
  60% {
    transform: rotate(14deg);
  }
  40%,
  80% {
    transform: rotate(-12deg);
  }
}
.close {
  align-self: flex-start;
  margin-block-start: -0.5rem;
  margin-inline-end: -0.5rem;
}
</style>
