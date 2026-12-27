<script setup lang="ts">
import { ClockIcon, CpuIcon, FolderIcon, MemoryStickIcon, UsersIcon } from '@orbiont/assets';
import { computed, onMounted, onUnmounted, ref, shallowRef, watch } from 'vue';
import { useRouter } from 'vue-router';

import { serverMetrics, type ServerMetrics } from '../../api';
import MetricChart from '../../components/MetricChart.vue';
import Notice from '../../components/Notice.vue';
import SlowCheck from '../../components/SlowCheck.vue';
import TabBar from '../../components/TabBar.vue';
import { useServer } from '../../composables/servers';
import { isNative } from '../../composables/serverTabs';
import { formatSize, formatUptime, formatLocale, t, tn } from '../../i18n';
import { PERIODS, merge, secondsOn, seriesOf, windowOf, type Measure, type MetricRange, type MetricRow } from '../../metrics';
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

const info = shallowRef<ServerMetrics | null>(null);
/** The whole day: every period is drawn from here, without asking again. */
const rows = shallowRef<MetricRow[]>([]);
const hover = ref<number | null>(null);
const now = computed(() => info.value?.now ?? 0);
let timer: ReturnType<typeof setTimeout> | undefined;
let open = true;

/** Once the last answer is in, so that they never pile up. */
async function follow() {
  clearTimeout(timer);
  const id = props.serverId;
  if (!document.hidden) {
    try {
      const news = await serverMetrics(id, rows.value.at(-1)?.at ?? null);
      if (id !== props.serverId) return;
      rows.value = merge(rows.value, news.rows, news.whole, news.now);
      info.value = news;
    } catch {
      // The next round tries again.
    }
  }
  if (!open || id !== props.serverId) return;
  clearTimeout(timer);
  timer = setTimeout(() => void follow(), 2000);
}
const onVisible = () => void (document.hidden || follow());

watch(range, (value) => {
  localStorage.setItem(KEY, value);
  hover.value = null;
});
watch(
  () => props.serverId,
  () => {
    [info.value, rows.value, hover.value] = [null, [], null];
    void follow();
  },
);
onMounted(() => {
  void follow();
  document.addEventListener('visibilitychange', onVisible);
});
onUnmounted(() => {
  open = false;
  clearTimeout(timer);
  document.removeEventListener('visibilitychange', onVisible);
});

const percent = (value: number) =>
  new Intl.NumberFormat(formatLocale.value, { style: 'percent', maximumFractionDigits: value < 10 ? 1 : 0 }).format(value / 100);
const size = (mb: number) => formatSize(mb * 1024 ** 2);
const count = (value: number) => new Intl.NumberFormat(formatLocale.value, { maximumFractionDigits: 1 }).format(value);

const last = computed(() => info.value?.current);
const storage = computed(() => info.value?.storage);
const memoryLimit = computed(
  () => info.value?.memoryLimitMb ?? (record.value && !isNative(record.value.kind) ? record.value.ramMb : null),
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
      detail: last.value && info.value ? tn('usage.cores', info.value.cores) : measuring,
    },
    running && {
      id: 'memory',
      icon: MemoryStickIcon,
      label: t('usage.memory'),
      hint: isNative(record.value?.kind) ? undefined : t('usage.memoryHint'),
      value: last.value ? size(last.value.memoryMb) : '',
      detail: !last.value
        ? measuring
        : info.value?.memoryLimitMb
          ? t('usage.of', { total: size(info.value.memoryLimitMb) })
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

const period = computed(() => windowOf(range.value, now.value));
const onTime = computed(() => secondsOn(rows.value, range.value, now.value));

const charts = computed(() => {
  if (!rows.value.length) return [];
  const chart = (
    id: Measure,
    label: string,
    format: (value: number) => string,
    options: { ceiling?: number; limit?: number | null; whole?: boolean; inMb?: boolean } = {},
  ) => {
    const { places, total } = seriesOf(rows.value, id, range.value, now.value);
    const highest = Math.max(options.limit ?? 0, ...places.map((place) => place.max));
    // Gigabytes once there is one, so that the marks of the axis are round.
    const unit = options.inMb && highest >= 1024 ? 1024 : 1;
    const shown = (value: number) => (options.inMb ? (value ? size(value * unit) : '0') : format(value));
    return {
      id,
      label,
      format: shown,
      points: places.map(({ at, avg, max }) => ({
        at,
        avg: (options.whole ? Math.round(avg) : avg) / unit,
        max: max / unit,
      })),
      ceiling: options.ceiling,
      whole: options.whole,
      limit: options.limit ? options.limit / unit : null,
      header: total ? t('metrics.summary', { avg: format(total.avg), peak: format(total.max) }) : '',
    };
  };
  return [
    chart('cpu', t('usage.cpu'), percent, { ceiling: 100 }),
    chart('memory', t('usage.memory'), size, { inMb: true, limit: memoryLimit.value }),
    chart('storage', t('metrics.storage'), size, { inMb: true, limit: limitGb.value ? limitGb.value * 1024 : null }),
    chart('players', t('tabs.players'), count, { whole: true }),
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

    <SlowCheck :server-id="serverId" />

    <div class="flex flex-wrap items-center gap-3">
      <TabBar v-model="range" :tabs="ranges" :label="t('metrics.range')" compact />
      <span v-if="onTime" class="text-sm text-tertiary">
        {{ t('metrics.onTime', { time: formatUptime(onTime) }) }}
      </span>
    </div>

    <p v-if="info && !rows.length" class="panel m-0 text-center text-secondary">{{ t('metrics.empty') }}</p>
    <p v-else-if="!info" class="text-secondary">{{ t('common.loading') }}</p>
    <section v-for="chart in charts" v-else :key="chart.id" class="panel">
      <div class="mb-3 flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1">
        <h3 class="panel-title">{{ chart.label }}</h3>
        <span class="text-sm text-secondary">{{ chart.header }}</span>
      </div>
      <MetricChart
        v-model:hover="hover"
        :label="chart.label"
        :points="chart.points"
        :from="period.from"
        :to="period.to"
        :step="PERIODS[range].step"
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
