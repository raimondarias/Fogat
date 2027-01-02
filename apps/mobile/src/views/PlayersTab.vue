<script setup lang="ts">
import { Backpack, Ban, Check, ChevronRight, LogOut, MessageCircle, ShieldCheck, ShieldOff, UserCheck, UserMinus } from 'lucide-vue-next';
import { computed, onMounted, onUnmounted, ref, watch } from 'vue';

import Switch from '../components/Switch.vue';
import Sheet from '../components/Sheet.vue';
import { confirm, run } from '../feedback';
import { formatDate, formatTime, problem, t, type TextKey } from '../i18n';
import { ask, link, may, onWelcome, type Deed, type Player, type Server } from '../link';
import { isBedrock } from '../kinds';
import InventorySheet from './InventorySheet.vue';

const props = defineProps<{ server: Server }>();
/** Chorus only knows who its operators are. */
const simple = computed(() => props.server.kind === 'Chorus');
const hasBans = computed(() => !isBedrock(props.server.kind) || props.server.kind === 'Altay');
const players = ref<Player[] | null>(null);
const whitelist = ref(false);
/** The PC's Fogat can read what these players carry: an older one cannot in Bedrock. */
const carries = ref(true);
/** The player whose things are on screen. */
const looking = ref('');
const failed = ref('');
const chosen = ref<Player | null>(null);
const writing = ref(false);
const text = ref('');
const added = ref('');
const working = ref(false);

async function load() {
  failed.value = '';
  try {
    const all = (await ask({ do: 'players', server: props.server.id })) as { players: Player[]; whitelist: boolean; bedrock?: boolean; carries?: boolean };
    players.value = all.players;
    whitelist.value = all.whitelist;
    carries.value = all.carries ?? !all.bedrock;
    if (chosen.value) chosen.value = all.players.find((p) => p.name === chosen.value?.name) ?? chosen.value;
  } catch (error) {
    failed.value = problem(error);
  }
}
onMounted(load);
onUnmounted(onWelcome(() => void load()));
watch(() => props.server.players.join(), load);

/** Always the same colour for the same name. */
const hue = (name: string) => [...name].reduce((sum, c) => (sum * 31 + c.charCodeAt(0)) % 360, 7);
const online = computed(() => players.value?.filter((p) => p.online) ?? []);
const rest = computed(() => players.value?.filter((p) => !p.online) ?? []);
const ready = computed(() => link.phase === 'online' && !working.value);

async function act(action: Deed, name: string, done: TextKey, extra?: string) {
  working.value = true;
  const good = await run(() => ask({ do: 'player', server: props.server.id, action, name, text: extra }), t(done, { name }));
  working.value = false;
  if (good) await load();
  return good;
}
async function sure(action: 'kick' | 'ban' | 'op', player: Player) {
  const yes = await confirm({
    title: t(`player.${action}Title`, { name: player.name }),
    text: t(`player.${action}Text`),
    yes: t(`player.${action}`),
    danger: action !== 'op',
  });
  if (yes && (await act(action, player.name, `player.${action}Done`))) chosen.value = null;
}
async function sendMessage() {
  if (!chosen.value || !text.value.trim()) return;
  if (await act('message', chosen.value.name, 'player.messageDone', text.value.trim())) {
    writing.value = false;
    text.value = '';
  }
}
async function setWhitelist(on: boolean) {
  working.value = true;
  await run(() => ask({ do: 'whitelist', server: props.server.id, on }), t('save.done'));
  await load();
  working.value = false;
}
async function allow() {
  const name = added.value.trim();
  if (name && (await act('allow', name, 'player.allowDone'))) added.value = '';
}
function look(name: string) {
  close();
  looking.value = name;
}
function close() {
  chosen.value = null;
  writing.value = false;
  text.value = '';
}
</script>

<template>
  <div class="page stack arrive">
    <p v-if="failed" class="card">{{ failed }}</p>
    <template v-else-if="!players">
      <span class="sr" role="status">{{ t('common.loading') }}</span>
      <div v-for="n in 4" :key="n" class="ghost" style="height: 3.75rem" />
    </template>
    <template v-else>
      <section v-for="group in [{ title: 'players.online' as const, all: online }, { title: 'players.rest' as const, all: rest }]" :key="group.title" class="stack group">
        <template v-if="group.all.length || group.title === 'players.online'">
          <h2>{{ t(group.title) }} <span class="soft">{{ group.all.length }}</span></h2>
          <p v-if="!group.all.length" class="soft">{{ t('players.nobody') }}</p>
          <TransitionGroup v-else tag="ul" name="who" class="list">
            <li v-for="p in group.all" :key="p.name">
              <component :is="may(server.id, 'players') ? 'button' : 'div'" type="button" class="item row" @click="may(server.id, 'players') && (chosen = p)">
                <span class="face" :class="p.online ? 'here' : ''" :style="{ '--hue': hue(p.name) }" aria-hidden="true">{{ p.name.replace(/^\./, '').charAt(0).toUpperCase() }}</span>
                <span class="grow">
                  <span class="name cut" dir="auto">{{ p.name }}</span>
                  <span v-if="!p.online && p.lastSeen" class="soft small">{{ formatDate(p.lastSeen) }}</span>
                  <span v-else-if="p.playedMinutes" class="soft small">{{ formatTime(p.playedMinutes * 60) }}</span>
                </span>
                <span v-if="p.banned" class="tag bad">{{ t('player.isBanned') }}</span>
                <span v-else-if="p.op" class="tag">{{ t('player.isOp') }}</span>
                <ChevronRight v-if="may(server.id, 'players')" :size="18" class="soft flip" aria-hidden="true" />
              </component>
            </li>
          </TransitionGroup>
        </template>
      </section>
      <form v-if="may(server.id, 'players') && !simple" class="stack group" @submit.prevent="allow">
        <h2><label for="allow">{{ t('players.allowTitle') }}</label></h2>
        <label v-if="link.features" class="card row">
          <span class="grow">{{ t('players.whitelist') }}</span>
          <Switch :model-value="whitelist" :disabled="!ready || server.busy" @update:model-value="setWhitelist" />
        </label>
        <p v-else class="soft small">{{ whitelist ? t('players.listOn') : t('players.listOff') }}</p>
        <div class="row">
          <input id="allow" v-model="added" class="field" type="text" maxlength="40" autocomplete="off" autocapitalize="none" autocorrect="off" spellcheck="false" :placeholder="t('players.name')" />
          <button type="submit" class="button" :disabled="!ready || !added.trim()">{{ t('players.add') }}</button>
        </div>
      </form>
    </template>

    <Transition name="sheet" appear>
    <Sheet v-if="chosen" :title="chosen.name" @close="close">
      <form v-if="writing" class="stack" @submit.prevent="sendMessage">
        <input v-model="text" class="field" type="text" maxlength="200" enterkeyhint="send" autofocus :aria-label="t('player.message')" :placeholder="t('player.messageHint')" />
        <button type="submit" class="button main wide" :disabled="!ready || !text.trim()">{{ t('console.send') }}</button>
      </form>
      <div v-else class="deeds">
        <button v-if="link.features >= 3 && carries" type="button" class="deed" :disabled="link.phase !== 'online'" @click="look(chosen.name)"><Backpack :size="22" aria-hidden="true" />{{ t('inventory.title') }}</button>
        <template v-if="chosen.online && !simple">
          <button type="button" class="deed" :disabled="!ready" @click="writing = true"><MessageCircle :size="22" aria-hidden="true" />{{ t('player.message') }}</button>
          <button type="button" class="deed" :disabled="!ready" @click="sure('kick', chosen)"><LogOut class="flip" :size="22" aria-hidden="true" />{{ t('player.kick') }}</button>
        </template>
        <button v-if="chosen.whitelisted && !simple" type="button" class="deed" :disabled="!ready" @click="act('disallow', chosen.name, 'player.disallowDone')"><UserMinus :size="22" aria-hidden="true" />{{ t('player.disallow') }}</button>
        <button v-else-if="!simple" type="button" class="deed" :disabled="!ready" @click="act('allow', chosen.name, 'player.allowDone')"><UserCheck :size="22" aria-hidden="true" />{{ t('player.allow') }}</button>
        <template v-if="may(server.id, 'players', 'command')">
          <button v-if="chosen.op" type="button" class="deed" :disabled="!ready" @click="act('deop', chosen.name, 'player.deopDone')"><ShieldOff :size="22" aria-hidden="true" />{{ t('player.deop') }}</button>
          <button v-else type="button" class="deed" :disabled="!ready" @click="sure('op', chosen)"><ShieldCheck :size="22" aria-hidden="true" />{{ t('player.op') }}</button>
        </template>
        <template v-if="hasBans">
        <button v-if="chosen.banned" type="button" class="deed" :disabled="!ready" @click="act('pardon', chosen.name, 'player.pardonDone')"><Check :size="22" aria-hidden="true" />{{ t('player.pardon') }}</button>
        <button v-else type="button" class="deed bad" :disabled="!ready" @click="sure('ban', chosen)"><Ban :size="22" aria-hidden="true" />{{ t('player.ban') }}</button>
        </template>
      </div>
      <button type="button" class="button wide" @click="close">{{ t('common.close') }}</button>
    </Sheet>
    </Transition>
    <Transition name="sheet" appear>
      <InventorySheet v-if="looking" :server="server" :name="looking" @close="looking = ''" />
    </Transition>
  </div>
</template>

<style scoped>
.group {
  gap: 0.5rem;
}
.group + .group {
  margin-top: 0.75rem;
}
.face {
  display: grid;
  place-items: center;
  width: 2.25rem;
  height: 2.25rem;
  border-radius: 0.625rem;
  position: relative;
  background: hsl(var(--hue) 45% 34%);
  color: #fff;
  font-weight: 600;
  flex-shrink: 0;
}
.here::after {
  content: '';
  position: absolute;
  inset-inline-end: -0.1875rem;
  bottom: -0.1875rem;
  width: 0.75rem;
  height: 0.75rem;
  border: 2px solid var(--card);
  border-radius: 50%;
  background: var(--good);
}
.who-enter-active,
.who-leave-active,
.who-move {
  transition: transform 0.35s var(--ease), opacity 0.25s;
}
.who-enter-from,
.who-leave-to {
  opacity: 0;
  transform: translateX(calc(var(--way) * -16px));
}
.deeds {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 0.625rem;
}
.deed {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  justify-content: space-between;
  gap: 0.75rem;
  min-height: 5.25rem;
  padding: 0.875rem;
  border-radius: 1.25rem;
  background: var(--raised);
  color: var(--strong);
  font-weight: 500;
  line-height: 1.25;
  text-align: start;
  transition: transform 0.35s var(--spring), opacity 0.2s;
}
.deed:active:not(:disabled) {
  transform: scale(0.95);
  transition-duration: 0.08s;
}
.deed:disabled {
  opacity: 0.45;
}
.deed.bad {
  background: var(--bad-back);
  color: var(--bad);
}
.deed:last-child:nth-child(odd) {
  grid-column: 1 / -1;
  min-height: 0;
  flex-direction: row;
  align-items: center;
  justify-content: flex-start;
}
.name {
  display: block;
  color: var(--strong);
}
.tag.bad {
  background: var(--bad-back);
  color: var(--bad);
}
</style>
