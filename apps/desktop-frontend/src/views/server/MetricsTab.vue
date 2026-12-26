<script setup lang="ts">
import { ClockIcon, CpuIcon, FolderIcon, MemoryStickIcon, UsersIcon } from '@orbiont/assets';
import { computed, onMounted, onUnmounted, ref, watch } from 'vue';
import { useRouter } from 'vue-router';

import {
  metricsHistory,
  serverUsage,
  storageStatus,
  type MetricHistory,
  type MetricRange,
  type MetricValues,
  type ServerUsage,
  type StorageStatus,
} from '../../api';
import MetricChart from '../../components/MetricChart.vue';
import Notice from '../../components/Notice.vue';
import UnitSwitch from '../../components/UnitSwitch.vue';
import { useServer } from '../../composables/servers';
import { isNative } from '../../composables/serverTabs';
import { formatSize, formatUptime, locale, t, tn } from '../../i18n';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

const props = defineProps<{ serverId: number }>();
const router = useRouter();
const { record, state } = useServer(() => props.serverId);

const KEY = 'fogat-metrics-range';
const RANGES = ['1h', '6h', '12h', '1d'] as const;
const range = ref<MetricRange>(RANGES.find((one) => one === localStorage.getItem(KEY)) ?? '1h');
const ranges = computed(() => [
  { value: '1h' as const, label: t('metrics.hour') },
  { value: '6h' as const, label: t('metrics.sixHours') },
  { value: '12h' as const, label: t('metrics.halfDay') },
  { value: '1d' as const, label: t('metrics.day') },
]);

const usage = ref<ServerUsage | null>(null);
const storage = ref<StorageStatus | null>(null);
const history = ref<MetricHistory | null>(null);
const hover = ref<number | null>(null);
const now = ref(Date.now() / 1000);
let loadedAt = 0;
let timer: ReturnType<typeof setInterval> | undefined;

async function loadHistory() {
  const [id, wanted] = [props.serverId, range.value];
  loadedAt = Date.now();
  try {
    const result = await metricsHistory(id, wanted);
    if (id === props.serverId && wanted === range.value) history.value = result;
  } catch {
    // Only informative: the next round tries again.
  }
}

async function refresh() {
  if (document.hidden) return;
  now.value = Date.now() / 1000;
  const id = props.serverId;
  if (Date.now() - loadedAt >= (range.value === '1h' ? 10_000 : 60_000)) void loadHistory();
  try {
    const [used, stored] = await Promise.all([serverUsage(id), storageStatus(id)]);
    if (id === props.serverId) [usage.value, storage.value] = [used, stored];
  } catch {
    // The next round tries again.
  }
}

watch(range, (value) => {
  localStorage.setItem(KEY, value);
  [history.value, hover.value] = [null, null];
  void loadHistory();
});
watch(
  () => props.serverId,
  () => {
    [usage.value, storage.value, history.value, hover.value] = [null, null, null, null];
    loadedAt = 0;
    void refresh();
  },
);
onMounted(() => {
  void refresh();
  timer = setInterval(() => void refresh(), 2000);
  document.addEventListener('visibilitychange', refresh);
});
onUnmounted(() => {
  clearInterval(timer);
  document.removeEventListener('visibilitychange', refresh);
});

const percent = (value: number) =>
  new Intl.NumberFormat(locale.value, { style: 'percent', maximumFractionDigits: value < 10 ? 1 : 0 }).format(value / 100);
const size = (mb: number) => formatSize(mb * 1024 ** 2);
const count = (value: number) => new Intl.NumberFormat(locale.value, { maximumFractionDigits: 1 }).format(value);

const last = computed(() => usage.value?.samples.at(-1));
const memoryLimit = computed(
  () => usage.value?.memoryLimitMb ?? (record.value && !isNative(record.value.kind) ? record.value.ramMb : null),
);
const limitGb = computed(() => storage.value?.limitGb ?? null);
const storagePercent = computed(() =>
  limitGb.value && storage.value?.bytes != null
    ? Math.floor((storage.value.bytes * 100) / (limitGb.value * 1024 ** 3))
    : 0,
);

const tiles = computed(() => {
  const running = Boolean(state.value?.running);
  const measuring = t('usage.measuring');
  const stored = storage.value;
  return [
    running && {
      id: 'cpu',
      icon: CpuIcon,
      label: t('usage.cpu'),
      hint: t('usage.cpuHint'),
      value: last.value ? percent(last.value.cpu) : '',
      detail: last.value && usage.value ? tn('usage.cores', usage.value.cores) : measuring,
    },
    running && {
      id: 'memory',
      icon: MemoryStickIcon,
      label: t('usage.memory'),
      hint: isNative(record.value?.kind) ? undefined : t('usage.memoryHint'),
      value: last.value ? size(last.value.memoryMb) : '',
      detail: !last.value
        ? measuring
        : usage.value?.memoryLimitMb
          ? t('usage.of', { total: size(usage.value.memoryLimitMb) })
          : '',
    },
    {
      id: 'storage',
      icon: FolderIcon,
      label: t('metrics.storage'),
      value: stored?.bytes != null ? formatSize(stored.bytes) : '',
      detail:
        stored?.bytes == null
          ? measuring
          : stored.limitGb
            ? t('usage.of', { total: `${count(stored.limitGb)} GB` })
            : t('metrics.noLimit'),
    },
    {
      id: 'uptime',
      icon: ClockIcon,
      label: t('usage.uptime'),
      value: running && state.value?.startedAt ? formatUptime(now.value - state.value.startedAt) : '',
      detail: running ? '' : t('metrics.off'),
    },
    running && {
      id: 'players',
      icon: UsersIcon,
      label: t('tabs.players'),
      value: String(state.value?.players.length ?? 0),
      detail: state.value?.maxPlayers ? t('usage.of', { total: state.value.maxPlayers }) : '',
    },
  ].filter((tile) => tile !== false);
});

type Place = { at: number; avg: number; max: number };

/** One line from end to end: 0 while the server was off, or the `last` value
 * for what stays the same meanwhile. */
function joined(points: Place[], data: MetricHistory, last: boolean): Place[] {
  const known = new Map(points.map((point) => [point.at, point]));
  const latest = points.at(-1)?.at ?? data.from;
  // The minute under way is not written yet: that is not being off.
  const recent = now.value - latest < data.stretch + 150;
  const end = recent ? latest + data.stretch : data.to;
  const all: Place[] = [];
  for (let at = data.from; at < end; at += data.stretch) {
    const before = all.at(-1);
    const point = known.get(at) ?? (last ? before && { ...before, at } : { at, avg: 0, max: 0 });
    if (point) all.push(point);
  }
  return all;
}

type Pick = (values: MetricValues) => { avg: number; max: number } | null;

const charts = computed(() => {
  const data = history.value;
  if (!data?.summary) return [];
  const chart = (
    id: string,
    label: string,
    pick: Pick,
    format: (value: number) => string,
    options: { ceiling?: number; limit?: number | null; whole?: boolean; unit?: number; keeps?: boolean } = {},
  ) => {
    const unit = options.unit ?? 1;
    const points = data.points.flatMap((point) => {
      const value = pick(point);
      if (!value) return [];
      const average = options.whole ? Math.round(value.avg) : value.avg;
      return [{ at: point.at, avg: average / unit, max: value.max / unit }];
    });
    const total = data.summary && pick(data.summary);
    return {
      id,
      label,
      points: points.length ? joined(points, data, options.keeps ?? false) : [],
      format,
      ceiling: options.ceiling,
      whole: options.whole,
      limit: options.limit ? options.limit / unit : null,
      header: total
        ? t('metrics.summary', {
            avg: options.whole ? count(total.avg) : format(total.avg / unit),
            peak: format(total.max / unit),
          })
        : '',
    };
  };
  /** Gigabytes once there is one, so that the marks of the axis are round. */
  const sizes = (pick: Pick, limit: number | null) => {
    const total = data.summary && pick(data.summary);
    const unit = Math.max(total?.max ?? 0, limit ?? 0) >= 1024 ? 1024 : 1;
    return { unit, format: (value: number) => (value ? size(value * unit) : '0') };
  };
  const memory = sizes((values) => values.memory, memoryLimit.value);
  const storageLimit = limitGb.value ? limitGb.value * 1024 : null;
  const disk = sizes((values) => values.storage, storageLimit);
  return [
    chart('cpu', t('usage.cpu'), (values) => values.cpu, percent, { ceiling: 100 }),
    chart('memory', t('usage.memory'), (values) => values.memory, memory.format, {
      unit: memory.unit,
      limit: memoryLimit.value,
    }),
    chart('storage', t('metrics.storage'), (values) => values.storage, disk.format, {
      unit: disk.unit,
      keeps: true,
      limit: storageLimit,
    }),
    chart('players', t('tabs.players'), (values) => values.players, count, { whole: true }),
  ].filter((one) => one.points.length);
});
</script>

<template>
  <div class="flex flex-col gap-4">
    <Notice v-if="storagePercent >= 90" kind="warning">
      {{ storagePercent >= 100 ? t('metrics.full') : t('metrics.near', { percent: storagePercent }) }}
      <template #actions>
        <Button @click="router.push({ query: { tab: 'startup' } })">{{ t('metrics.changeLimit') }}</Button>
      </template>
    </Notice>

    <section :aria-label="t('metrics.now')" class="tiles">
      <div v-for="tile in tiles" :key="tile.id" class="tile" :title="tile.hint">
        <p class="name"><component :is="tile.icon" class="size-icon-sm" aria-hidden="true" /> {{ tile.label }}</p>
        <p class="value">
          {{ tile.value }} <span v-if="tile.detail" class="detail">{{ tile.detail }}</span>
        </p>
      </div>
    </section>

    <div class="flex flex-wrap items-center gap-3">
      <UnitSwitch v-model="range" :units="ranges" :label="t('metrics.range')" />
      <span v-if="history?.summary" class="text-sm text-tertiary">
        {{ t('metrics.onTime', { time: formatUptime(history.summary.minutes * 60) }) }}
      </span>
    </div>

    <p v-if="history && !history.summary" class="panel m-0 text-center text-secondary">{{ t('metrics.empty') }}</p>
    <p v-else-if="!history" class="text-secondary">{{ t('common.loading') }}</p>
    <section v-for="chart in charts" v-else :key="chart.id" class="panel">
      <div class="mb-3 flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1">
        <h3 class="panel-title">{{ chart.label }}</h3>
        <span class="text-sm text-secondary">{{ chart.header }}</span>
      </div>
      <MetricChart
        v-model:hover="hover"
        :label="chart.label"
        :points="chart.points"
        :from="history.from"
        :to="history.to"
        :stretch="history.stretch"
        :range="range"
        :format="chart.format"
        :ceiling="chart.ceiling"
        :limit="chart.limit"
        :whole="chart.whole"
      />
    </section>
  </div>
</template>

<style scoped>
.tiles {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(10rem, 1fr));
  gap: 0.625rem;
}
.tile {
  min-width: 0;
  border: 1px solid var(--surface-5);
  border-radius: 0.875rem;
  background: var(--surface-2);
  padding: 0.5rem 0.75rem;
}
.name {
  display: flex;
  align-items: center;
  gap: 0.375rem;
  margin: 0;
  color: var(--color-text-tertiary);
  font-size: 0.8125rem;
  line-height: 1.25rem;
}
.value {
  margin: 0;
  color: var(--color-text-primary);
  font-size: 1.125rem;
  font-weight: 590;
  line-height: 1.5rem;
}
.detail {
  color: var(--color-text-tertiary);
  font-size: 0.8125rem;
  font-weight: 450;
}
</style>
