<script setup lang="ts">
import { CheckCircleIcon, TriangleAlertIcon, XIcon } from '@orbiont/assets';

import { dismissTask, useProgress, type Task } from '../composables/tasks';
import { t } from '../i18n';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import ProgressBar from './ProgressBar.vue';
import ProjectIcon from './ProjectIcon.vue';

const props = defineProps<{ task: Task }>();
const { step, percent } = useProgress(() => props.task.serverId);

function goOn() {
  dismissTask(props.task.id);
  props.task.next?.run();
}
</script>

<template>
  <div
    class="rounded-2xl border border-solid bg-surface-3 p-4 shadow-2xl"
    :class="task.state === 'error' ? 'border-red' : 'border-surface-5'"
    :role="task.state === 'error' ? 'alert' : undefined"
  >
    <div class="flex items-center gap-3">
      <span class="relative shrink-0">
        <ProjectIcon :url="task.icon" class="size-11" />
        <span v-if="task.state !== 'running'" class="absolute -bottom-1.5 -end-1.5 flex rounded-full bg-surface-3 p-0.5">
          <component
            :is="task.state === 'done' ? CheckCircleIcon : TriangleAlertIcon"
            class="size-icon-sm"
            :class="task.state === 'done' ? 'text-green' : 'text-red'"
            aria-hidden="true"
          />
        </span>
      </span>
      <div class="min-w-0 flex-1">
        <p class="m-0 truncate font-bold text-contrast" :title="task.title">{{ task.title }}</p>
        <p v-if="task.state === 'running'" class="m-0 flex gap-2 text-sm text-secondary">
          <span class="min-w-0 flex-1 truncate" aria-live="polite">{{ step || t('content.preparing') }}</span>
          <span v-if="percent !== null" class="shrink-0 font-semibold tabular-nums text-primary">{{ percent }}%</span>
        </p>
        <p v-else class="m-0 break-words text-sm" aria-live="polite">{{ task.text }}</p>
      </div>
      <button v-if="task.state !== 'running'" type="button" class="icon-button self-start" :aria-label="t('common.close')" @click="dismissTask(task.id)">
        <XIcon class="size-icon-sm" aria-hidden="true" />
      </button>
    </div>
    <ProgressBar v-if="task.state === 'running'" :percent="percent" :label="task.title" class="mt-3" />
    <div v-if="task.state === 'running' && task.cancel" class="mt-3 flex justify-end">
      <Button size="sm" :aria-label="`${t('common.cancel')}: ${task.title}`" @click="task.cancel()">
        <XIcon aria-hidden="true" /> {{ t('common.cancel') }}
      </Button>
    </div>
    <div v-else-if="task.state === 'done' && task.next" class="mt-3 flex justify-end">
      <Button type="colored" size="sm" :aria-label="`${task.next.label}: ${task.title}`" @click="goOn">{{ task.next.label }}</Button>
    </div>
  </div>
</template>
