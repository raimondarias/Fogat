<script setup lang="ts">
import { ClockIcon, CpuIcon, MemoryStickIcon, UsersIcon } from '@orbiont/assets';
import { computed, onMounted, onUnmounted, ref, watch } from 'vue';

import { serverUsage, type ServerUsage, type UsageSample } from '../api';
import { useServer } from '../composables/servers';
import { isNative } from '../composables/serverTabs';
import { formatSize, formatUptime, locale, t, tn } from '../i18n';
import Sparkline from './Sparkline.vue';

/** How the running server is doing, at a glance. */
const props = defineProps<{ serverId: number }>();
const { record, state } = useServer(() => props.serverId);

const usage = ref<ServerUsage | null>(null);
const now = ref(Date.now() / 1000);
let timer: ReturnType<typeof setInterval> | undefined;

async function refresh() {
  now.value = Date.now() / 1000;
  if (document.hidden) return;
  const id = props.serverId;
  try {
    const result = await serverUsage(id);
    if (id === props.serverId) usage.value = result;
  } catch {
    // Only informative: the next round tries again.
  }
}
watch(
  () => props.serverId,
  () => {
    usage.value = null;
    void refresh();
  },
);
onMounted(() => {
  void refresh();
  timer = setInterval(() => void refresh(), 2000);
});
onUnmounted(() => clearInterval(timer));

const samples = computed(() => usage.value?.samples ?? []);
const last = computed(() => samples.value.at(-1));

const percent = (value: number) =>
  new Intl.NumberFormat(locale.value, { style: 'percent', maximumFractionDigits: value < 10 ? 1 : 0 }).format(value / 100);
const size = (mb: number) => formatSize(mb * 1024 ** 2);

const charts = computed(() => {
  const list = [
    {
      id: 'cpu',
      icon: CpuIcon,
      label: t('usage.cpu'),
      hint: t('usage.cpuHint'),
      read: (sample: UsageSample) => sample.cpu,
      format: percent,
      detail: usage.value ? tn('usage.cores', usage.value.cores) : '',
      max: 100,
    },
    {
      id: 'memory',
      icon: MemoryStickIcon,
      label: t('usage.memory'),
      hint: isNative(record.value?.kind) ? undefined : t('usage.memoryHint'),
      read: (sample: UsageSample) => sample.memoryMb,
      format: size,
      detail: usage.value?.memoryLimitMb ? t('usage.of', { total: size(usage.value.memoryLimitMb) }) : '',
      max: Math.max(usage.value?.memoryLimitMb ?? 0, ...samples.value.map((sample) => sample.memoryMb)),
    },
  ];
  return list.map((chart) => {
    const values = samples.value.map(chart.read);
    const value = last.value ? chart.format(chart.read(last.value)) : '';
    return {
      ...chart,
      values,
      value,
      summary: t('usage.chart', {
        label: chart.label,
        value,
        min: chart.format(Math.min(...values)),
        max: chart.format(Math.max(...values)),
      }),
      describe: (index: number) => {
        const seconds = Math.round((last.value?.at ?? 0) - (samples.value[index]?.at ?? 0));
        return `${chart.format(values[index] ?? 0)} · ${seconds ? t('usage.ago', { seconds }) : t('usage.now')}`;
      },
    };
  });
});
</script>

<template>
  <section class="grid grid-cols-[1.6fr_1.75fr_1fr_0.8fr] gap-2.5" :aria-label="t('usage.label')">
    <div v-for="chart in charts" :key="chart.id" class="tile" :title="chart.hint">
      <div class="shrink-0">
        <p class="name"><component :is="chart.icon" class="size-icon-sm" aria-hidden="true" /> {{ chart.label }}</p>
        <p class="value">
          <template v-if="chart.value">
            {{ chart.value }} <span v-if="chart.detail" class="detail">{{ chart.detail }}</span>
          </template>
          <span v-else class="detail">{{ t('usage.measuring') }}</span>
        </p>
      </div>
      <Sparkline
        v-if="chart.values.length"
        class="min-w-0 flex-1"
        :values="chart.values"
        :max="chart.max"
        :label="chart.summary"
        :describe="chart.describe"
      />
    </div>
    <div class="tile">
      <div class="min-w-0">
        <p class="name"><ClockIcon class="size-icon-sm" aria-hidden="true" /> {{ t('usage.uptime') }}</p>
        <p class="value truncate">{{ state?.startedAt ? formatUptime(now - state.startedAt) : '' }}</p>
      </div>
    </div>
    <div class="tile">
      <div class="min-w-0">
        <p class="name"><UsersIcon class="size-icon-sm" aria-hidden="true" /> {{ t('tabs.players') }}</p>
        <p class="value">
          {{ state?.players.length ?? 0 }}
          <span v-if="state?.maxPlayers" class="detail">{{ t('usage.of', { total: state.maxPlayers }) }}</span>
        </p>
      </div>
    </div>
  </section>
</template>

<style scoped>
.tile {
  display: flex;
  align-items: center;
  gap: 0.75rem;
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
  white-space: nowrap;
}
.detail {
  color: var(--color-text-tertiary);
  font-size: 0.8125rem;
  font-weight: 450;
}
</style>
