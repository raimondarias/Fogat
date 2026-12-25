<script setup lang="ts">
import { BellRing, ChevronRight, ChevronsUpDown, Settings, X } from 'lucide-vue-next';
import { ref } from 'vue';

import Logo from '../components/Logo.vue';
import { run } from '../feedback';
import { t } from '../i18n';
import { link } from '../link';
import { push, turnOn } from '../push';
import { openServer } from '../route';
import { statusOf } from '../status';

defineEmits<{ settings: []; pcs: [] }>();

const KEY = `fogat-notices-later-${link.room}`;
const later = ref(localStorage.getItem(KEY) === '1');
function notNow() {
  later.value = true;
  localStorage.setItem(KEY, '1');
}
</script>

<template>
  <header class="top">
    <Logo :scale="2" />
    <button type="button" class="icon" :aria-label="t('settings.title')" @click="$emit('settings')"><Settings :size="22" aria-hidden="true" /></button>
  </header>
  <main class="page stack">
    <h1>
      <button type="button" class="pc" @click="$emit('pcs')">
        <span class="cut">{{ link.pc }}</span>
        <ChevronsUpDown :size="20" class="soft" aria-hidden="true" />
        <span class="sr">{{ t('pcs.change') }}</span>
      </button>
    </h1>
    <slot />
    <section v-if="push === 'off' && !later && link.phase === 'online'" class="card row">
      <BellRing :size="22" class="bell" aria-hidden="true" />
      <div class="grow stack ask">
        <p>{{ t('notices.offer') }}</p>
        <div><button type="button" class="button" @click="run(turnOn)">{{ t('notices.turnOn') }}</button></div>
      </div>
      <button type="button" class="icon close" :aria-label="t('common.notNow')" @click="notNow"><X :size="20" aria-hidden="true" /></button>
    </section>
    <ul v-if="link.servers?.length" class="stack">
      <li v-for="server in link.servers" :key="server.id">
        <button type="button" class="card server row" @click="openServer(server.id)">
          <span class="dot" :class="statusOf(server).look" />
          <span class="grow">
            <span class="name cut">{{ server.name }}</span>
            <span class="soft small cut line">{{ t(statusOf(server).text) }} · {{ server.kind }} {{ server.version }}</span>
          </span>
          <span v-if="server.ready" class="tag">{{ server.players.length }}<template v-if="server.maxPlayers">/{{ server.maxPlayers }}</template><span class="sr"> {{ t('tab.players') }}</span></span>
          <ChevronRight :size="20" class="soft" aria-hidden="true" />
        </button>
      </li>
    </ul>
    <p v-else-if="link.servers" class="card soft">{{ t('home.empty') }}</p>
  </main>
</template>

<style scoped>
.top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  max-width: 40rem;
  margin: 0 auto;
  padding: calc(0.5rem + env(safe-area-inset-top)) 0.5rem 0.5rem 1rem;
}
.pc {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  max-width: 100%;
  min-height: 2.75rem;
  color: inherit;
  font: inherit;
  text-align: left;
}
.server {
  width: 100%;
  text-align: left;
}
.name {
  display: block;
  color: var(--strong);
  font-weight: 500;
  font-size: 1.0625rem;
}
.line {
  display: block;
}
.bell {
  color: var(--brand);
  align-self: flex-start;
}
.close {
  align-self: flex-start;
  margin: -0.5rem -0.5rem 0 0;
}
</style>
