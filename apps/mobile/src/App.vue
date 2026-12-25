<script setup lang="ts">
import { CloudOff, LoaderCircle, MonitorOff } from 'lucide-vue-next';
import { computed, onMounted, ref, watch } from 'vue';

import Logo from './components/Logo.vue';
import PcsSheet from './components/PcsSheet.vue';
import SettingsSheet from './components/SettingsSheet.vue';
import Sheet from './components/Sheet.vue';
import { question, toast, toasts } from './feedback';
import { locale, t } from './i18n';
import { link, onNotice, reconnect } from './link';
import { noticeText } from './notices';
import { checkPush } from './push';
import { route } from './route';
import HomeView from './views/HomeView.vue';
import PairView from './views/PairView.vue';
import ServerView from './views/ServerView.vue';

/** Opened from the QR with the phone's camera. It leaves the address at once. */
const invite = ref('');
const invites = ref(0);
/** Pairing one more PC, with others already there. */
const adding = ref(false);
function takeInvite() {
  if (!location.hash.startsWith('#1.')) return;
  invite.value = location.href;
  invites.value++;
  adding.value = true;
  history.replaceState(history.state, '', location.pathname);
}
takeInvite();
addEventListener('hashchange', takeInvite);

const settings = ref(false);
const choosing = ref(false);
function add() {
  choosing.value = false;
  invites.value++;
  adding.value = true;
}
const server = computed(() => link.servers?.find((s) => s.id === route.server));
const trouble = computed(() => (link.phase === 'online' ? null : link.phase === 'pcOff' ? 'pcOff' : link.phase === 'noNetwork' ? 'noNetwork' : 'connecting'));
const icons = { pcOff: MonitorOff, noNetwork: CloudOff, connecting: LoaderCircle };

function answer(yes: boolean) {
  question.value?.resolve(yes);
  question.value = null;
}
onNotice((notice) => toast(notice.kind === 'restarting' ? 'plain' : 'bad', noticeText(notice, locale.value).join('. ')));
onMounted(checkPush);
watch(() => link.room + link.phase, () => link.phase === 'online' && void checkPush());
watch(() => link.removed, (pc) => pc && link.pcs.length > 1 && toast('bad', t('pair.removed', { pc })));
</script>

<template>
  <div v-if="link.phase === 'starting'" class="starting"><Logo :scale="4" /></div>
  <PairView v-else-if="link.phase === 'unpaired' || adding" :key="invites" :invite="invite" @used="invite = ''" @done="adding = false" />
  <component :is="server ? ServerView : HomeView" v-else :key="link.room" :server="server!" @settings="settings = true" @pcs="choosing = true">
    <div v-if="trouble" class="trouble" role="status">
      <component :is="icons[trouble]" :size="22" :class="trouble === 'connecting' ? 'spin' : ''" aria-hidden="true" />
      <div class="grow">
        <p class="what">{{ t(`trouble.${trouble}`) }}</p>
        <p v-if="trouble !== 'connecting'" class="soft small">{{ t(`trouble.${trouble}Text`) }}</p>
      </div>
      <button v-if="trouble !== 'connecting'" type="button" class="button" @click="reconnect">{{ t('common.retry') }}</button>
    </div>
  </component>

  <PcsSheet v-if="choosing" @add="add" @close="choosing = false" />
  <SettingsSheet v-if="settings" @close="settings = false" />
  <Sheet v-if="question" :title="question.title" @close="answer(false)">
    <p>{{ question.text }}</p>
    <div class="row">
      <button type="button" class="button grow" autofocus @click="answer(false)">{{ t('common.cancel') }}</button>
      <button type="button" class="button grow" :class="question.danger ? 'danger' : 'main'" @click="answer(true)">{{ question.yes }}</button>
    </div>
  </Sheet>
  <div class="toasts" aria-live="polite">
    <p v-for="one in toasts" :key="one.id" class="toast" :class="one.kind">{{ one.text }}</p>
  </div>
</template>

<style scoped>
.starting {
  height: 100%;
  display: grid;
  place-items: center;
}
.trouble {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.75rem;
  width: calc(100% - 2rem);
  max-width: 38rem;
  margin: 0 auto 0.75rem;
  padding: 0.75rem 1rem;
  border-radius: 1rem;
  background: var(--card);
  border: 1px solid var(--line);
}
.trouble .button {
  width: 100%;
}
main .trouble {
  width: 100%;
  margin: 0;
}
.what {
  color: var(--strong);
  font-weight: 500;
}
.toasts {
  position: fixed;
  inset: calc(0.75rem + env(safe-area-inset-top)) 1rem auto;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 0.5rem;
  pointer-events: none;
}
.toast {
  max-width: 36rem;
  padding: 0.75rem 1rem;
  border-radius: 0.875rem;
  background: var(--raised);
  border: 1px solid var(--line);
  color: var(--strong);
  box-shadow: 0 6px 24px rgb(0 0 0 / 0.3);
  overflow-wrap: anywhere;
}
.toast.bad {
  background: var(--bad-back);
}
</style>
