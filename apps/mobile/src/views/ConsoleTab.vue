<script setup lang="ts">
import { ArrowDown, SendHorizontal } from 'lucide-vue-next';
import { nextTick, onMounted, onUnmounted, ref, shallowRef } from 'vue';

import { coloursOf, looksOf } from '../../../desktop-frontend/src/ansi';
import { append, piecesOf, type Entry } from '../../../desktop-frontend/src/consoleLog';
import { run } from '../feedback';
import { t } from '../i18n';
import { ask, link, may, onConsole, onWelcome, type Line, type Server } from '../link';

const props = defineProps<{ server: Server; typing: boolean }>();
const MOST = 1000;
const entries = shallowRef<Entry[]>([]);
const box = ref<HTMLElement>();
const atEnd = ref(true);
const text = ref('');
const sending = ref(false);
let last = { run: -1, seq: -1 };

function add(lines: Line[]) {
  let kept = entries.value;
  const fresh = lines.filter((l) => l.run > last.run || (l.run === last.run && l.seq > last.seq));
  const newest = fresh.at(-1);
  if (!newest) return;
  // Another start: another console.
  if (newest.run !== last.run) kept = [];
  last = newest;
  entries.value = append([...kept], fresh.filter((l) => l.run === newest.run)).slice(-MOST);
  if (atEnd.value) void nextTick(toEnd);
}
function toEnd() {
  if (box.value) box.value.scrollTop = box.value.scrollHeight;
}
function onScroll() {
  const b = box.value;
  if (b) atEnd.value = b.scrollHeight - b.scrollTop - b.clientHeight < 40;
}
const load = () => run(async () => add((await ask({ do: 'console', server: props.server.id })) as Line[]));

const offs = [onConsole((server, lines) => server === props.server.id && add(lines)), onWelcome(() => void load())];
onMounted(() => link.phase === 'online' && void load());
onUnmounted(() => {
  offs.forEach((off) => off());
  void ask({ do: 'leaveConsole' }).catch(() => undefined);
});

async function send() {
  const command = text.value.trim();
  if (!command) return;
  sending.value = true;
  if (await run(() => ask({ do: 'command', server: props.server.id, text: command }))) {
    text.value = '';
    atEnd.value = true;
  }
  sending.value = false;
}
</script>

<template>
  <div class="console" :class="{ typing, reads: !may(server.id, 'command') }">
    <div ref="box" class="lines" role="log" :aria-label="t('tab.console')" tabindex="0" @scroll.passive="onScroll">
      <p v-if="!entries.length" class="soft">{{ t('console.empty') }}</p>
      <div v-for="(e, i) in entries" dir="ltr" :key="`${e.seq}-${i}`" class="line" :class="[e.level, e.kind]">
        <span v-if="e.time" class="time">{{ e.time.slice(0, 5) }}</span>
        <span class="said"><span v-for="(part, n) in piecesOf(e)" :key="n" :class="[looksOf(part), { who: 'source' in part }]" :style="coloursOf(part)">{{ part.text }}</span><template v-if="e.details.length"><br /><span class="soft">{{ e.details.slice(0, 6).join('\n') }}</span></template></span>
      </div>
    </div>
    <Transition name="up"><button v-if="!atEnd" type="button" class="button end" :aria-label="t('console.end')" @click="toEnd"><ArrowDown :size="20" aria-hidden="true" /></button></Transition>
    <form v-if="may(server.id, 'command')" dir="ltr" class="row write" @submit.prevent="send">
      <input
        v-model="text"
        class="field mono"
        type="text"
        maxlength="500"
        enterkeyhint="send"
        autocomplete="off"
        autocapitalize="none"
        autocorrect="off"
        spellcheck="false"
        :aria-label="t('console.command')"
        :placeholder="server.running ? t('console.command') : t('console.off')"
        :disabled="!server.running"
      />
      <button type="submit" class="button main send" :aria-label="t('console.send')" :disabled="sending || !text.trim() || !server.running || link.phase !== 'online'">
        <SendHorizontal :size="20" aria-hidden="true" />
      </button>
    </form>
  </div>
</template>

<style scoped>
.console {
  position: relative;
  display: flex;
  flex-direction: column;
  height: 100%;
  max-width: 60rem;
  margin: 0 auto;
  padding-bottom: var(--dock);
  transition: padding-bottom 0.35s var(--ease);
}
/* The menu is out of the way of the keyboard. */
.typing {
  padding-bottom: 0;
}
.lines {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  overscroll-behavior: contain;
  padding: 0.5rem 1rem;
  font-family: ui-monospace, 'SF Mono', Menlo, 'Roboto Mono', monospace;
  font-size: 0.8125rem;
  line-height: 1.5;
}
.line {
  display: flex;
  gap: 0.6rem;
  padding: 0.0625rem 0;
}
.time {
  color: var(--soft);
  flex-shrink: 0;
}
.said {
  min-width: 0;
  overflow-wrap: anywhere;
  white-space: pre-wrap;
}
.error .said {
  color: var(--bad);
}
.warn .said {
  color: var(--warn);
}
.join .said,
.ready .said {
  color: var(--good);
}
.leave .said,
.debug .said {
  color: var(--soft);
}
.who {
  font-weight: 500;
  color: var(--strong);
}
.said .painted {
  color: var(--on-dark);
}
@media (prefers-color-scheme: light) {
  .said .painted {
    color: var(--on-light);
  }
}
.bold {
  font-weight: 700;
}
.dim {
  opacity: 0.7;
}
.italic {
  font-style: italic;
}
.underline {
  text-decoration: underline;
}
.strike {
  text-decoration: line-through;
}
.write {
  gap: 0.5rem;
  margin: 0.5rem 1rem 0;
  padding: 0.3125rem 0.3125rem 0.3125rem 0.375rem;
  border: 1px solid var(--line);
  border-radius: 1.5rem;
  background: var(--card);
  transition: border-color 0.2s;
}
.typing .write {
  margin-bottom: 0.5rem;
}
.write:focus-within {
  border-color: var(--brand);
}
.write .field {
  min-height: 2.75rem;
  border: 0;
  background: none;
}
.mono {
  font-family: ui-monospace, 'SF Mono', Menlo, monospace;
}
.send {
  flex-shrink: 0;
  width: 2.75rem;
  min-height: 2.75rem;
  padding: 0;
  border-radius: 50%;
}
.end {
  position: absolute;
  inset-inline-end: 1rem;
  bottom: calc(var(--dock) + 4.5rem);
  width: 2.75rem;
  min-height: 2.75rem;
  padding: 0;
  border-radius: 50%;
  box-shadow: var(--shade);
}
.reads .end {
  bottom: calc(var(--dock) + 0.75rem);
}
.typing .end {
  bottom: 5rem;
}
.up-enter-active,
.up-leave-active {
  transition: transform 0.35s var(--spring), opacity 0.2s;
}
.up-enter-from,
.up-leave-to {
  opacity: 0;
  transform: translateY(12px) scale(0.7);
}
</style>
