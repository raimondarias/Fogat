<script setup lang="ts">
import { CheckCircleIcon, CircleAlertIcon, CopyIcon, TriangleAlertIcon } from '@orbiont/assets';
import { computed, onMounted, onUnmounted, ref, shallowRef, watch } from 'vue';
import { useRouter } from 'vue-router';

import {
  diagnosisInstall,
  diagnosisRun,
  diagnosisState,
  errorMessage,
  type Diagnosis,
  type DiagnosisArea,
  type DiagnosisCause,
} from '../api';
import { needsRestart } from '../composables/restart';
import { copyText, useServer } from '../composables/servers';
import type { ServerTab } from '../composables/serverTabs';
import { comma, formatTime, formatLocale, t, type TextKey } from '../i18n';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Notice from './Notice.vue';
import ProgressBar from './ProgressBar.vue';

const props = defineProps<{ serverId: number }>();
const router = useRouter();
const { state } = useServer(() => props.serverId);

const data = shallowRef<Diagnosis | null>(null);
const error = ref('');
/** A measure asked from here that has not answered yet. */
const asked = ref(false);
const installing = ref(false);
/** When the server that does not have spark yet started. */
const sparkAfter = ref<number | null>(null);
const canMeasure = computed(
  () => Boolean(state.value?.ready) && (sparkAfter.value === null || sparkAfter.value !== state.value?.startedAt),
);
let timer: ReturnType<typeof setTimeout> | undefined;
let round = 0;

/** Each call replaces the one before, so that polls never pile up. */
async function refresh() {
  clearTimeout(timer);
  const mine = ++round;
  try {
    const next = await diagnosisState(props.serverId);
    if (mine !== round) return;
    data.value = next;
    // Someone who left this tab while it was measuring still sees why it failed.
    if (next.failed && !asked.value && next.elapsed == null) error.value = errorMessage(next.failed);
  } catch (failure) {
    if (mine !== round) return;
    if (!data.value) error.value = errorMessage(failure);
  }
  if (asked.value || data.value?.elapsed != null) timer = setTimeout(() => void refresh(), 2000);
}

function forget() {
  clearTimeout(timer);
  round++;
}

async function analyse() {
  const id = props.serverId;
  error.value = '';
  asked.value = true;
  void refresh();
  try {
    await diagnosisRun(id);
  } catch (failure) {
    if (id === props.serverId) error.value = errorMessage(failure);
  }
  if (id !== props.serverId || !alive) return;
  await refresh();
  asked.value = false;
}

async function installSpark() {
  const id = props.serverId;
  error.value = '';
  installing.value = true;
  try {
    await diagnosisInstall(id);
    // A server that is on does not have it until it starts again.
    sparkAfter.value = state.value?.running ? state.value.startedAt : null;
    needsRestart(id);
  } catch (failure) {
    if (id === props.serverId) error.value = errorMessage(failure);
  }
  if (id !== props.serverId || !alive) return;
  installing.value = false;
  await refresh();
}

let alive = true;
watch(
  () => props.serverId,
  () => {
    forget();
    [data.value, error.value, asked.value, installing.value] = [null, '', false, false];
    sparkAfter.value = null;
    void refresh();
  },
);
// What the server has may change while it is stopped or starting.
watch(
  () => [state.value?.running, state.value?.ready],
  () => void refresh(),
);
onMounted(() => void refresh());
onUnmounted(() => {
  alive = false;
  forget();
});

const measuring = computed(() => asked.value || data.value?.elapsed != null);
const left = computed(() => Math.max(0, (data.value?.seconds ?? 0) - (data.value?.elapsed ?? 0)));
const percent = computed(() =>
  data.value?.seconds ? Math.round(100 - (left.value * 100) / data.value.seconds) : null,
);
const report = computed(() => (measuring.value ? null : (data.value?.last ?? null)));

const number = (value: number, decimals = 1) =>
  new Intl.NumberFormat(formatLocale.value, { maximumFractionDigits: decimals }).format(value);

const VERDICTS = {
  good: { icon: CheckCircleIcon, color: 'text-green', text: 'diagnosis.good' },
  uneven: { icon: TriangleAlertIcon, color: 'text-orange', text: 'diagnosis.uneven' },
  slow: { icon: CircleAlertIcon, color: 'text-red', text: 'diagnosis.slow' },
} as const;

const AREAS: Record<DiagnosisArea, TextKey> = {
  entities: 'diagnosis.area.entities',
  blockEntities: 'diagnosis.area.blockEntities',
  chunks: 'diagnosis.area.chunks',
  blockTicks: 'diagnosis.area.blockTicks',
  commands: 'diagnosis.area.commands',
  other: 'diagnosis.area.other',
};

interface Advice {
  title: string;
  text: string;
  todo: string;
  tab?: ServerTab;
  button?: TextKey;
  crowds?: boolean;
}

function adviceOf(cause: DiagnosisCause, budget: number): Advice {
  const share = (ms: number) => ({
    percent: number((ms * 100) / budget, 0),
    ms: number(ms),
    budget: number(budget),
  });
  switch (cause.kind) {
    case 'source':
      return {
        title: cause.name,
        text: t('diagnosis.source.text', { name: cause.name, ...share(cause.ms) }),
        todo: t('diagnosis.source.todo'),
        tab: 'content',
        button: 'diagnosis.openContent',
      };
    case 'area':
      return {
        title: t(AREAS[cause.area]),
        text: t('diagnosis.area.text', share(cause.ms)),
        todo: cause.area === 'other' ? '' : t(`diagnosis.todo.${cause.area}`),
        ...(cause.area === 'chunks' ? { tab: 'properties', button: 'diagnosis.openProperties' } : {}),
        crowds: cause.area === 'entities',
      };
    case 'memory':
      return {
        title: t('diagnosis.memory.title'),
        text: t('diagnosis.memory.text', { percent: number(cause.percent, 0) }),
        todo: t('diagnosis.memory.todo'),
        tab: 'startup',
        button: 'diagnosis.openStartup',
      };
    case 'computer':
      return {
        title: t('diagnosis.computer.title'),
        text: t('diagnosis.computer.text', { others: number(cause.others, 0) }),
        todo: t('diagnosis.computer.todo'),
      };
  }
}

const causes = computed(() => {
  const found = report.value;
  return found ? found.causes.map((cause) => adviceOf(cause, found.budget)) : [];
});
const crowds = computed(() => report.value?.crowds.slice(0, 3) ?? []);
const readable = (name: string) => name.replace(/^[a-z0-9_.-]+:/, '').replaceAll('_', ' ');
const teleport = (x: number, z: number) => `/tp @s ${x} ~ ${z}`;

const bars = computed(() => {
  const found = report.value;
  if (!found) return [];
  return [
    ...found.sources.map(({ name, ms }) => ({ id: `source:${name}`, label: name, ms })),
    ...found.areas.map(({ area, ms }) => ({ id: `area:${area}`, label: t(AREAS[area]), ms })),
  ]
    .filter((bar) => bar.ms >= 0.05)
    .sort((a, b) => b.ms - a.ms)
    .slice(0, 8)
    .map((bar) => ({ ...bar, width: Math.min(100, (bar.ms * 100) / found.budget) }));
});
</script>

<template>
  <p v-if="data?.support === 'unavailable'" class="m-0 text-sm text-tertiary">{{ t('diagnosis.unavailable') }}</p>

  <section v-else-if="data || error" class="panel">
    <div class="flex flex-wrap items-center gap-x-4 gap-y-3">
      <div class="min-w-48 flex-1">
        <h3 class="panel-title">{{ t('diagnosis.title') }}</h3>
        <p class="m-0 mt-1 text-sm text-secondary">{{ t('diagnosis.intro') }}</p>
        <p v-if="data?.support === 'ready' && !measuring && !state?.ready" class="m-0 mt-1 text-sm text-secondary">
          {{ t('diagnosis.startFirst') }}
        </p>
      </div>
      <Button v-if="data?.support === 'ready'" type="colored" :disabled="measuring || !canMeasure" @click="analyse">
        {{ t('diagnosis.analyse') }}
      </Button>
    </div>

    <Notice v-if="error" kind="error" class="mt-4">{{ error }}</Notice>

    <template v-if="data?.support === 'install'">
      <p class="m-0 mt-4 leading-relaxed text-secondary">{{ t('diagnosis.needsSpark') }}</p>
      <Button type="colored" class="mt-3" :loading="installing" :disabled="state?.busy" @click="installSpark">
        {{ t('diagnosis.install') }}
      </Button>
    </template>

    <Notice v-else-if="data?.support === 'outdated'" kind="warning" class="mt-4">
      {{ t('diagnosis.outdated') }}
      <template #actions>
        <Button @click="router.push({ query: { tab: 'content' } })">{{ t('diagnosis.openContent') }}</Button>
      </template>
    </Notice>

    <div v-if="measuring" class="mt-4">
      <ProgressBar :percent="percent" :label="t('diagnosis.title')" />
      <p class="m-0 mt-2 text-sm text-primary">
        {{ left > 0 ? t('diagnosis.left', { seconds: left }) : t('diagnosis.preparing') }}
      </p>
      <p class="m-0 mt-1 text-sm text-secondary">{{ t('diagnosis.playNormally') }}</p>
    </div>

    <div v-if="report" class="mt-5">
      <div class="flex flex-wrap items-center gap-x-3 gap-y-1" role="status">
        <component
          :is="VERDICTS[report.verdict].icon"
          class="size-5 shrink-0"
          :class="VERDICTS[report.verdict].color"
          aria-hidden="true"
        />
        <strong class="text-lg text-contrast">{{ t(VERDICTS[report.verdict].text) }}</strong>
        <span class="text-sm text-tertiary">{{ t('diagnosis.at', { time: formatTime(report.at) }) }}</span>
      </div>
      <p class="m-0 mt-1 text-sm text-secondary">
        {{
          t('diagnosis.numbers', {
            tps: number(report.tps),
            target: number(report.targetTps),
            median: number(report.median),
            p95: number(report.p95),
            budget: number(report.budget),
          })
        }}
      </p>

      <template v-if="causes.length || report.verdict !== 'good'">
        <h4 class="m-0 mt-5 text-sm font-bold text-contrast">{{ t('diagnosis.causes') }}</h4>
        <p v-if="!causes.length" class="m-0 mt-2 text-secondary">{{ t('diagnosis.noCause') }}</p>
        <ol v-else class="m-0 mt-2 flex list-decimal flex-col gap-4 ps-5">
          <li v-for="(cause, index) in causes" :key="index">
            <p class="m-0 font-semibold text-contrast">{{ cause.title }}</p>
            <p class="m-0 mt-0.5 text-primary">{{ cause.text }}</p>
            <p v-if="cause.todo" class="m-0 mt-0.5 text-secondary">{{ cause.todo }}</p>
            <ul v-if="cause.crowds && crowds.length" class="m-0 mt-2 flex list-none flex-col gap-2 p-0">
              <li v-for="crowd in crowds" :key="`${crowd.world}:${crowd.x}:${crowd.z}`" class="crowd">
                <div class="min-w-48 flex-1">
                  <p class="m-0 text-primary">
                    {{ t('diagnosis.crowd', { count: number(crowd.count), x: crowd.x, z: crowd.z, world: crowd.world }) }}
                  </p>
                  <p class="m-0 text-sm text-secondary">
                    {{ crowd.most.map(([name, count]) => `${readable(name)} (${number(count)})`).join(comma) }}
                  </p>
                </div>
                <Button
                  :aria-label="`${t('common.copy')}: ${teleport(crowd.x, crowd.z)}`"
                  @click="copyText(teleport(crowd.x, crowd.z))"
                >
                  <CopyIcon aria-hidden="true" /> {{ teleport(crowd.x, crowd.z) }}
                </Button>
              </li>
            </ul>
            <Button v-if="cause.tab && cause.button" class="mt-2" @click="router.push({ query: { tab: cause.tab } })">
              {{ t(cause.button) }}
            </Button>
          </li>
        </ol>
      </template>

      <template v-if="bars.length">
        <h4 class="m-0 mt-5 text-sm font-bold text-contrast">{{ t('diagnosis.usage') }}</h4>
        <ul class="m-0 mt-2 flex list-none flex-col gap-2 p-0">
          <li v-for="bar in bars" :key="bar.id">
            <div class="flex items-baseline justify-between gap-3 text-sm text-primary">
              <span class="min-w-0 truncate" :title="bar.label">{{ bar.label }}</span>
              <span class="shrink-0">{{ number(bar.ms) }} ms</span>
            </div>
            <div class="track" aria-hidden="true"><span :style="{ width: `${bar.width}%` }" /></div>
          </li>
        </ul>
      </template>
    </div>
  </section>
</template>

<style scoped>
.crowd {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.75rem;
  border: 1px solid var(--surface-5);
  border-radius: 0.75rem;
  padding: 0.5rem 0.75rem;
}
.track {
  margin-top: 0.25rem;
  height: 0.375rem;
  overflow: hidden;
  border-radius: 999px;
  background: var(--surface-5);
}
.track > span {
  display: block;
  height: 100%;
  border-radius: 999px;
  background: var(--color-brand);
}
</style>
