<script setup lang="ts">
import { CircleAlertIcon, SparklesIcon, TriangleAlertIcon, XIcon } from '@orbiont/assets';
import { computed, onBeforeUnmount, ref, watch } from 'vue';
import type { RouteLocationRaw } from 'vue-router';
import { useRouter } from 'vue-router';

import { findRepairs, type Repair } from '../api';
import { confirm } from '../composables/feedback';
import { pending, repair as applyRepair, useServer } from '../composables/servers';
import { useServerActions } from '../composables/serverActions';
import type { Problem, ProblemId } from '../consoleLog';
import { openSettings } from '../composables/settingsWindow';
import { formatRam, t, type TextKey } from '../i18n';
import HostingWindow from './HostingWindow.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

/** What the console says, explained: what happened, how to fix it and where. */
const props = defineProps<{ serverId: number; problems: Problem[] }>();
defineEmits<{ dismiss: [problem: Problem]; show: [problem: Problem] }>();
const router = useRouter();
const { state } = useServer(() => props.serverId);
const { record, hostingBlocked, hosting, openHosting } = useServerActions(() => props.serverId);

function goTo(to: RouteLocationRaw | (() => void)) {
  if (typeof to === 'function') to();
  else void router.push(to);
}

const open = ref(false);
const shown = computed(() => (open.value ? props.problems : props.problems.slice(0, 1)));

const tab = (name: string, more = {}): RouteLocationRaw => ({ query: { tab: name, ...more } });
const FIX: Partial<Record<ProblemId, { label: TextKey; to: RouteLocationRaw | (() => void) }>> = {
  port: { label: 'tabs.properties', to: tab('properties') },
  java: { label: 'problem.goJava', to: () => openSettings('java') },
  memory: { label: 'problem.goMemory', to: tab('settings') },
  overloaded: { label: 'problem.goMemory', to: tab('settings') },
  newerWorld: { label: 'tabs.backups', to: tab('backups') },
  brokenWorld: { label: 'tabs.backups', to: tab('backups') },
  missingMod: { label: 'problem.goContent', to: tab('content') },
  duplicateMod: { label: 'problem.goContent', to: tab('content') },
  modConflict: { label: 'problem.goContent', to: tab('content') },
  pluginFailed: { label: 'problem.goContent', to: tab('content') },
  clientMod: { label: 'problem.goContent', to: tab('content') },
  javaOptions: { label: 'tabs.startup', to: tab('startup') },
  frozen: { label: 'tabs.properties', to: tab('properties') },
  pluginJava: { label: 'problem.goContent', to: tab('content') },
  config: { label: 'tabs.files', to: tab('files') },
  crash: { label: 'problem.goReport', to: tab('files', { folder: 'crash-reports' }) },
  offline: { label: 'tabs.properties', to: tab('properties') },
};

// What Fogat can do by itself, asked when the problems change.
/** The problems that were already asked about. */
const looked = ref('');
const repairs = ref<Partial<Record<ProblemId, Repair>>>({});
let wait: ReturnType<typeof setTimeout> | undefined;
let round = 0;
watch(
  () => `${props.serverId} ${props.problems.map((p) => `${p.id}:${p.seq}`).join()}`,
  () => {
    clearTimeout(wait);
    const mine = ++round;
    // A server that breaks says many things at once: better when it ends.
    wait = setTimeout(async () => {
      const list = props.problems.map(({ id, subject, java, text }) => ({ id, subject, java, text }));
      const found = list.length ? await findRepairs(props.serverId, list).catch(() => []) : [];
      if (mine !== round) return;
      repairs.value = Object.fromEntries(found.map((f) => [f.id, f.repair]));
      looked.value = list.map((p) => p.id).join();
    }, 600);
  },
  { immediate: true },
);
onBeforeUnmount(() => {
  clearTimeout(wait);
  round++;
});

/** Only when this PC cannot do more for it. */
const outgrown = (problem: Problem) =>
  problem.id === 'memory' &&
  looked.value.split(',').includes('memory') &&
  !repairs.value.memory &&
  !hostingBlocked.value;

function details(repair: Repair): string {
  switch (repair.action) {
    case 'port':
      return String(repair.port);
    case 'java':
      return String(repair.major);
    case 'memory':
      return formatRam(repair.ramMb);
    case 'view':
      return String(repair.distance);
    case 'install':
      return repair.missing.map((m) => m.title).join(', ');
    case 'update':
      return repair.title;
    case 'plainStartup':
      return '';
    default:
      return repair.files.map((file) => file.replace(/(\.jar)?(\.disabled)?$/i, '')).join(', ');
  }
}
const labelOf = (repair: Repair) => t(`repair.${repair.action}`, { value: details(repair) });

async function fix(repair: Repair) {
  const inside = state.value?.players.length ?? 0;
  const { confirmed } = await confirm({
    title: labelOf(repair),
    text: [
      t(`repair.${repair.action}.text`, { value: details(repair) }),
      t(!state.value?.running ? 'repair.starts' : inside ? 'repair.restartsPlayers' : 'repair.restarts'),
    ].join(' '),
    confirmLabel: t('repair.button'),
  });
  if (confirmed) await applyRepair(props.serverId, repair);
}

function title(problem: Problem): string {
  const subject = problem.subject || t('problem.someone');
  return t(`problem.${problem.id}`, { subject });
}
function text(problem: Problem): string {
  const key: TextKey =
    problem.id === 'pluginJava' && !problem.java ? 'problem.pluginFailed.text' : `problem.${problem.id}.text`;
  return t(key, { java: problem.java });
}
</script>

<template>
  <section v-if="problems.length" class="mb-3 flex flex-col gap-2" :aria-label="t('problem.title')">
    <article
      v-for="problem in shown"
      :key="problem.id"
      class="flex flex-wrap items-start gap-x-3 gap-y-2 rounded-2xl border border-solid px-4 py-3"
      :class="problem.level === 'error' ? 'border-red bg-highlight-red' : 'border-orange bg-highlight-orange'"
    >
      <component
        :is="problem.level === 'error' ? CircleAlertIcon : TriangleAlertIcon"
        class="mt-0.5 size-icon-sm shrink-0"
        :class="problem.level === 'error' ? 'text-red' : 'text-orange'"
        aria-hidden="true"
      />
      <div class="min-w-60 flex-1">
        <h3 class="m-0 break-words text-base font-bold text-contrast">
          {{ title(problem) }}
          <span v-if="problem.count > 1" class="text-sm font-medium text-primary">×{{ problem.count }}</span>
        </h3>
        <p class="m-0 mt-0.5 leading-relaxed">{{ text(problem) }}</p>
        <p v-if="outgrown(problem)" class="m-0 mt-1 leading-relaxed">
          {{ t('hosting.suggest') }}
          <button type="button" class="link-button" @click="openHosting">{{ t('hosting.open') }}</button>
        </p>
      </div>
      <div class="flex flex-wrap items-center justify-end gap-1">
        <Button type="quiet" @click="$emit('show', problem)">{{ t('problem.show') }}</Button>
        <Button
          v-if="repairs[problem.id]"
          type="colored"
          class="max-w-80"
          :disabled="state?.busy || pending[serverId] !== undefined"
          @click="fix(repairs[problem.id]!)"
        >
          <SparklesIcon aria-hidden="true" /> <span class="truncate">{{ labelOf(repairs[problem.id]!) }}</span>
        </Button>
        <Button v-if="FIX[problem.id]" @click="goTo(FIX[problem.id]!.to)">
          {{ t(FIX[problem.id]!.label) }}
        </Button>
        <button
          type="button"
          class="icon-button !text-primary"
          :aria-label="`${t('problem.dismiss')}: ${title(problem)}`"
          :title="t('problem.dismiss')"
          @click="$emit('dismiss', problem)"
        >
          <XIcon class="size-icon-sm" aria-hidden="true" />
        </button>
      </div>
    </article>
    <button v-if="problems.length > 1" type="button" class="link-button self-start" :aria-expanded="open" @click="open = !open">
      {{ open ? t('problem.less') : t('problem.more', { count: problems.length - 1 }) }}
    </button>
    <HostingWindow v-if="hosting && record" :server="record" @close="hosting = false" />
  </section>
</template>
