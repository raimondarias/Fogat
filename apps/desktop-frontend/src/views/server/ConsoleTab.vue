<script setup lang="ts">
import { ChevronRightIcon, ContractIcon, CopyIcon, EraserIcon, ExpandIcon, SearchIcon } from '@orbiont/assets';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { computed, nextTick, onMounted, onUnmounted, ref, shallowRef, watch } from 'vue';

import { consoleHistory, sendConsoleCommand, type ConsoleLine } from '../../api';
import ConsoleProblems from '../../components/ConsoleProblems.vue';
import ConsoleRow from '../../components/ConsoleRow.vue';
import UsageStrip from '../../components/UsageStrip.vue';
import FilterPills from '../../components/FilterPills.vue';
import { useWide } from '../../composables/popup';
import { copyText, run, useServer } from '../../composables/servers';
import { append, filterOf, findProblems, type Entry, type Filter, type Problem } from '../../consoleLog';
import { t } from '../../i18n';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

const props = defineProps<{ serverId: number }>();
const { state } = useServer(() => props.serverId);

const MAX_ENTRIES = 1000;
const entries = shallowRef<Entry[]>([]);
const box = ref<HTMLElement | null>(null);
const following = ref(true);
const command = ref('');
const sent: string[] = [];
let sentIndex = 0;
let incoming: ConsoleLine[] = [];
let lastSeq = -1;
let lastRun = -1;
let frame = 0;
let unlisten: UnlistenFn | undefined;
let unmounted = false;

const filters = ref<Filter[]>([]);
const query = ref('');
const words = computed(() => query.value.trim().toLowerCase());
const visible = computed(() =>
  entries.value.filter(
    (entry) =>
      (!filters.value.length || filters.value.includes(filterOf(entry))) &&
      (!words.value ||
        entry.raw.toLowerCase().includes(words.value) ||
        entry.details.some((line) => line.toLowerCase().includes(words.value))),
  ),
);
const pills = computed(() => {
  const count = { error: 0, warn: 0, players: 0, info: 0 };
  for (const entry of entries.value) count[filterOf(entry)]++;
  return [
    { id: 'error' as const, label: t('console.errors'), count: count.error },
    { id: 'warn' as const, label: t('console.warnings'), count: count.warn },
    { id: 'players' as const, label: t('tabs.players'), count: count.players },
    { id: 'info' as const, label: t('console.info'), count: 0 },
  ];
});

/** Dismissed until it happens again. */
const dismissed = ref<Record<string, number>>({});
const problems = computed(() =>
  findProblems(entries.value).filter((problem) => problem.seq > (dismissed.value[problem.id] ?? -1)),
);
const dismiss = (problem: Problem) => (dismissed.value = { ...dismissed.value, [problem.id]: problem.seq });

const marked = ref(-1);
async function show(problem: Problem) {
  filters.value = [];
  query.value = '';
  following.value = false;
  marked.value = problem.seq;
  await nextTick();
  box.value?.querySelector(`[data-seq="${problem.seq}"]`)?.scrollIntoView({ block: 'center' });
  box.value?.focus({ preventScroll: true });
}

function add(more: ConsoleLine[]) {
  const fresh = more.filter((line) => line.seq > lastSeq);
  const last = fresh.at(-1);
  if (!last) return;
  lastSeq = last.seq;
  // The server was started again: its console begins again too.
  const base = last.run === lastRun ? [...entries.value] : [];
  if (last.run !== lastRun) {
    dismissed.value = {};
    marked.value = -1;
  }
  lastRun = last.run;
  entries.value = append(base, fresh.filter((line) => line.run === last.run)).slice(-MAX_ENTRIES);
  void follow();
}

const copyVisible = () =>
  copyText(visible.value.flatMap((entry) => [entry.raw, ...entry.details]).join('\n'));

const wide = useWide();
watch([wide, visible], follow);

async function follow() {
  if (!following.value) return;
  await nextTick();
  if (box.value) box.value.scrollTop = box.value.scrollHeight;
}

/** Scrolling up pauses following; reaching the end resumes it. */
function onScroll() {
  const el = box.value;
  if (el) following.value = el.scrollHeight - el.scrollTop - el.clientHeight < 40;
}

function jumpToEnd() {
  following.value = true;
  void follow();
}

async function send() {
  const text = command.value.trim().replace(/^\//, '');
  if (!text) return;
  if (await run(() => sendConsoleCommand(props.serverId, text))) {
    if (sent.at(-1) !== text) sent.push(text);
    sentIndex = sent.length;
    command.value = '';
    jumpToEnd();
  }
}

/** Up and down go through the commands already sent, like any terminal. */
function recall(step: number) {
  sentIndex = Math.min(Math.max(sentIndex + step, 0), sent.length);
  command.value = sent[sentIndex] ?? '';
}

onMounted(async () => {
  // Listen first and load the history after: `seq` discards the repeated ones.
  const stop = await listen<{ serverId: number; line: ConsoleLine }>(
    'server-console',
    ({ payload }) => {
      if (payload.serverId !== props.serverId) return;
      incoming.push(payload.line);
      // Servers print hundreds of lines at once: draw them once per frame.
      frame ||= requestAnimationFrame(flush);
    },
  );
  if (unmounted) return stop();
  unlisten = stop;
  await run(async () => {
    const history = await consoleHistory(props.serverId);
    incoming = [...history, ...incoming];
    flush();
  });
});

function flush() {
  frame = 0;
  const batch = incoming.sort((a, b) => a.seq - b.seq);
  incoming = [];
  add(batch.filter((line, index) => line.seq !== batch[index - 1]?.seq));
}

onUnmounted(() => {
  unmounted = true;
  unlisten?.();
  cancelAnimationFrame(frame);
});
</script>

<template>
  <div
    class="flex min-h-0 flex-1 flex-col"
    :class="wide ? 'fixed inset-0 z-30 bg-surface-1 p-6' : ''"
  >
    <UsageStrip v-if="state?.running && !wide" :server-id="serverId" class="mb-3" />
    <ConsoleProblems :problems="problems" @dismiss="dismiss" @show="show" />
    <!-- One piece: filters, what the server says and what is sent to it. -->
    <div class="console flex min-h-0 flex-1 flex-col overflow-hidden rounded-2xl border border-solid border-surface-5">
    <div class="flex flex-wrap items-center gap-2 border-0 border-b border-solid border-surface-5 bg-surface-2 px-3 py-2">
      <FilterPills v-model="filters" :options="pills" :label="t('console.filters')" class="mr-auto" />
      <div class="flex min-w-[13rem] max-w-64 flex-1 items-center gap-2">
      <Input
        v-model="query"
        type="search" clearable :clear-label="t('common.clear')"
        :icon="SearchIcon"
        wrapper-class="min-w-0 flex-1"
        :aria-label="t('console.search')"
        :placeholder="t('common.search')"
      />
      <div class="flex">
        <button type="button" class="icon-button !size-8" :aria-label="t('console.copy')" :title="t('console.copy')" :disabled="!visible.length" @click="copyVisible">
          <CopyIcon class="size-icon-sm" aria-hidden="true" />
        </button>
        <button type="button" class="icon-button !size-8" :aria-label="t('console.clear')" :title="t('console.clear')" :disabled="!entries.length" @click="entries = []">
          <EraserIcon class="size-icon-sm" aria-hidden="true" />
        </button>
        <button type="button" class="icon-button !size-8" :aria-label="wide ? t('common.shrink') : t('common.expand')" :title="wide ? t('common.shrink') : t('common.expand')" @click="wide = !wide">
          <component :is="wide ? ContractIcon : ExpandIcon" class="size-icon-sm" aria-hidden="true" />
        </button>
      </div>
      </div>
    </div>
    <div class="relative flex min-h-56 flex-1 flex-col">
      <div
        ref="box"
        class="absolute inset-0 overflow-y-auto py-2 font-mono text-[13px] leading-relaxed focus-visible:-outline-offset-1"
        role="log"
        tabindex="0"
        :aria-label="t('tabs.console')"
        @scroll.passive="onScroll"
      >
        <p v-if="!visible.length" class="m-0 px-4 py-1 font-sans text-base text-secondary">
          <template v-if="entries.length">{{ t('console.noResults') }}</template>
          <template v-else>{{ state?.running ? t('console.waiting') : t('console.empty') }}</template>
        </p>
        <ConsoleRow v-for="entry in visible" :key="entry.seq" :entry="entry" :query="words" :marked="entry.seq === marked" />
      </div>
      <Button v-if="!following" class="!absolute bottom-3 right-5" @click="jumpToEnd">
        {{ t('console.latest') }}
      </Button>
    </div>
    <form class="prompt flex items-center gap-2 border-0 border-t border-solid border-surface-5 bg-surface-2 py-2 pl-4 pr-2" @submit.prevent="send">
      <ChevronRightIcon class="size-icon-sm shrink-0" :class="state?.running ? 'text-brand' : 'text-secondary'" aria-hidden="true" />
      <input
        v-model="command"
        class="min-w-0 flex-1 border-0 bg-transparent p-0 font-mono text-sm text-contrast outline-none placeholder:font-sans placeholder:text-secondary disabled:cursor-not-allowed"
        :aria-label="t('console.command')"
        :placeholder="state?.running ? t('console.placeholder') : t('console.stopped')"
        :disabled="!state?.running"
        autocomplete="off"
        autocapitalize="off"
        :spellcheck="false"
        @keydown.up.prevent="recall(-1)"
        @keydown.down.prevent="recall(1)"
      />
      <Button native-type="submit" :disabled="!state?.running || !command.trim()">
        {{ t('console.send') }}
      </Button>
    </form>
    </div>
  </div>
</template>

<style scoped>
.console {
  background: var(--console-bg);
}
.prompt {
  transition: background-color 0.12s;
}
.prompt:focus-within {
  background: var(--surface-3);
}
/* The command field has no border of its own. */
.prompt:has(input:focus-visible) {
  outline: 1px solid var(--color-brand);
  outline-offset: -1px;
}
</style>
