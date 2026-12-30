<script setup lang="ts">
import { Archive, CalendarClock, LoaderCircle, Pencil, Play, Plus, Power, RotateCw, Square, Terminal, Trash2 } from 'lucide-vue-next';
import { computed, onMounted, onUnmounted, ref } from 'vue';

import Sheet from '../../components/Sheet.vue';
import Switch from '../../components/Switch.vue';
import { confirm, run } from '../../feedback';
import { formatDate, problem, s } from '../../i18n';
import { ask, link, may, type Server, type Task } from '../../link';
import { useAnswer } from './load';
import { describeAction, describeWhen, ideas, newPlan, type Editing } from './tasks';
import TaskSheet from './TaskSheet.vue';
import Waiting from './Waiting.vue';

const props = defineProps<{ server: Server }>();
const { data, failed, load } = useAnswer<Task[]>(() => ({ do: 'tasks', server: props.server.id }));
const icons = { restart: RotateCw, start: Power, stop: Square, backup: Archive, command: Terminal };
/** A task can run any command: that takes more than seeing them. */
const full = computed(() => may(props.server.id, 'settings', 'command', 'power'));
const editing = ref<Editing | null>(null);
const chosen = ref<Task | null>(null);
const working = ref<number | null>(null);
const online = computed(() => link.phase === 'online' && working.value === null);

async function act(task: Task, work: () => Promise<unknown>, done?: string) {
  working.value = task.id;
  await run(work, done);
  await load();
  working.value = null;
}
const setEnabled = (task: Task, enabled: boolean) =>
  act(task, () => ask({ do: 'saveTask', server: props.server.id, id: task.id, plan: { ...task.plan, enabled } }));
function runNow(task: Task) {
  chosen.value = null;
  void act(task, () => ask({ do: 'runTask', server: props.server.id, id: task.id }), s('schedules.ran'));
}
function edit(task: Task) {
  chosen.value = null;
  editing.value = { task, plan: task.plan };
}
async function remove(task: Task) {
  chosen.value = null;
  const yes = await confirm({ title: s('schedules.deleteTitle'), text: `${describeAction(task.plan)} · ${describeWhen(task.plan)}`, yes: s('schedules.delete'), danger: true });
  if (yes) await act(task, () => ask({ do: 'deleteTask', server: props.server.id, id: task.id }), s('schedules.deleted'));
}
function saved() {
  editing.value = null;
  void load();
}
// They run by themselves: their dates change while this is open.
let timer: ReturnType<typeof setInterval> | undefined;
onMounted(() => (timer = setInterval(() => document.hidden || link.phase !== 'online' || void load(), 10_000)));
onUnmounted(() => clearInterval(timer));
</script>

<template>
  <Waiting v-if="!data" :failed="failed" @retry="load" />
  <div v-else class="stack">
    <p class="soft small">{{ s('schedules.text') }}</p>
    <button v-if="full" type="button" class="button main wide" :disabled="!online" @click="editing = { task: null, plan: newPlan() }"><Plus :size="20" aria-hidden="true" />{{ s('schedules.new') }}</button>
    <section v-if="!data.length" class="stack">
      <h2>{{ s('schedules.emptyTitle') }}</h2>
      <p class="soft">{{ s('schedules.emptyText') }}</p>
      <ul v-if="full" class="list">
        <li v-for="idea in ideas()" :key="idea.id">
          <button type="button" class="item row" :disabled="!online" @click="editing = { task: null, plan: idea.plan }"><CalendarClock :size="20" class="brand" aria-hidden="true" /><span class="grow">{{ idea.label }}</span><Plus :size="18" class="soft" aria-hidden="true" /></button>
        </li>
      </ul>
    </section>
    <ul v-else class="list">
      <li v-for="task in data" :key="task.id" class="task">
        <button type="button" class="item row grow" @click="chosen = task">
          <LoaderCircle v-if="working === task.id" :size="20" class="spin brand" aria-hidden="true" />
          <component :is="icons[task.plan.action]" v-else :size="20" class="brand" aria-hidden="true" />
          <span class="grow" :class="{ off: !task.plan.enabled }">
            <span class="what">{{ describeAction(task.plan) }}</span>
            <span class="soft small line">{{ describeWhen(task.plan) }}</span>
            <span v-if="task.lastError" class="small line wrong">{{ s('schedules.failed', { error: problem(task.lastError) }) }}</span>
            <span v-else-if="task.lastRun" class="soft small line">{{ s('schedules.last', { date: formatDate(task.lastRun * 1000) }) }}</span>
          </span>
        </button>
        <Switch :model-value="task.plan.enabled" :disabled="!online || !full" :aria-label="`${s('schedules.enabled')}: ${describeAction(task.plan)}`" @update:model-value="setEnabled(task, $event)" />
      </li>
    </ul>
    <Transition name="sheet" appear>
      <Sheet v-if="chosen" :title="describeAction(chosen.plan)" @close="chosen = null">
        <p class="soft">{{ describeWhen(chosen.plan) }}</p>
        <ul class="list raised">
          <li v-if="full"><button type="button" class="item row" :disabled="!online" @click="runNow(chosen)"><Play :size="20" aria-hidden="true" />{{ s('schedules.run') }}</button></li>
          <li v-if="full"><button type="button" class="item row" :disabled="!online" @click="edit(chosen)"><Pencil :size="20" aria-hidden="true" />{{ s('schedules.edit') }}</button></li>
          <li><button type="button" class="item row wrong" :disabled="!online" @click="remove(chosen)"><Trash2 :size="20" aria-hidden="true" />{{ s('schedules.delete') }}</button></li>
        </ul>
      </Sheet>
    </Transition>
    <Transition name="sheet" appear><TaskSheet v-if="editing" :server="server.id" :of="editing" @close="editing = null" @saved="saved" /></Transition>
  </div>
</template>

<style scoped>
.task {
  display: flex;
  align-items: center;
  padding-inline-end: 1rem;
}
.brand {
  color: var(--brand);
}
.what {
  display: block;
  color: var(--strong);
  font-weight: 500;
  overflow-wrap: anywhere;
}
.line {
  display: block;
}
.off {
  opacity: 0.6;
}
.wrong {
  color: var(--bad);
}
</style>
