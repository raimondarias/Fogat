<script setup lang="ts">
import { CheckCircleIcon, TriangleAlertIcon, XIcon } from '@orbiont/assets';

import { dismissToast, toasts } from '../composables/feedback';
import { tasks } from '../composables/tasks';
import { t } from '../i18n';
import TaskCard from './TaskCard.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
</script>

<template>
  <TransitionGroup
    tag="div"
    name="toast"
    class="notices pointer-events-none fixed top-[calc(1.5rem+var(--safe-top))] end-6 z-50 flex w-96 max-w-[calc(100vw-3rem)] flex-col gap-2"
    aria-live="polite"
  >
    <TaskCard v-for="task in tasks" :key="`task-${task.id}`" :task="task" class="pointer-events-auto" />
    <div
      v-for="toast in toasts"
      :key="toast.id"
      :role="toast.kind === 'error' ? 'alert' : undefined"
      class="pointer-events-auto flex items-start gap-3 rounded-xl border border-solid bg-surface-3 px-4 py-3 shadow-2xl"
      :class="toast.kind === 'error' ? 'border-red' : 'border-surface-5'"
    >
      <component
        :is="toast.kind === 'error' ? TriangleAlertIcon : CheckCircleIcon"
        class="mt-0.5 size-icon-sm shrink-0"
        :class="toast.kind === 'error' ? 'text-red' : 'text-green'"
        aria-hidden="true"
      />
      <span class="min-w-0 flex-1 break-words">{{ toast.text }}</span>
      <Button icon-only size="sm" :aria-label="t('common.close')" @click="dismissToast(toast.id)">
        <XIcon class="size-icon-sm" aria-hidden="true" />
      </Button>
    </div>
  </TransitionGroup>
</template>

<style scoped>
.toast-enter-active,
.toast-leave-active,
.toast-move {
  transition:
    opacity 0.18s,
    transform 0.22s ease-out;
}
.toast-enter-from,
.toast-leave-to {
  opacity: 0;
  transform: translateX(calc(var(--way) * 24px));
}
</style>
