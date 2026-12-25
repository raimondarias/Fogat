<script setup lang="ts">
import { CircleAlertIcon, TriangleAlertIcon, XIcon } from '@orbiont/assets';
import { computed, ref } from 'vue';
import type { RouteLocationRaw } from 'vue-router';
import { useRouter } from 'vue-router';

import type { Problem, ProblemId } from '../consoleLog';
import { openSettings } from '../composables/settingsWindow';
import { t, type TextKey } from '../i18n';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

/** What the console says, explained: what happened, how to fix it and where. */
const props = defineProps<{ problems: Problem[] }>();
defineEmits<{ dismiss: [problem: Problem]; show: [problem: Problem] }>();
const router = useRouter();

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
  pluginJava: { label: 'problem.goContent', to: tab('content') },
  config: { label: 'tabs.files', to: tab('files') },
  crash: { label: 'problem.goReport', to: tab('files', { folder: 'crash-reports' }) },
  offline: { label: 'tabs.properties', to: tab('properties') },
};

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
        class="mt-0.5 size-5 shrink-0"
        :class="problem.level === 'error' ? 'text-red' : 'text-orange'"
        aria-hidden="true"
      />
      <div class="min-w-60 flex-1">
        <h3 class="m-0 break-words text-base font-bold text-contrast">
          {{ title(problem) }}
          <span v-if="problem.count > 1" class="text-sm font-medium text-primary">×{{ problem.count }}</span>
        </h3>
        <p class="m-0 mt-0.5 leading-relaxed">{{ text(problem) }}</p>
      </div>
      <div class="flex shrink-0 items-center gap-1">
        <Button type="quiet" size="sm" @click="$emit('show', problem)">{{ t('problem.show') }}</Button>
        <Button v-if="FIX[problem.id]" size="sm" @click="goTo(FIX[problem.id]!.to)">
          {{ t(FIX[problem.id]!.label) }}
        </Button>
        <button
          type="button"
          class="icon-button !text-primary"
          :aria-label="`${t('problem.dismiss')}: ${title(problem)}`"
          :title="t('problem.dismiss')"
          @click="$emit('dismiss', problem)"
        >
          <XIcon class="size-4" aria-hidden="true" />
        </button>
      </div>
    </article>
    <button v-if="problems.length > 1" type="button" class="link-button self-start" :aria-expanded="open" @click="open = !open">
      {{ open ? t('problem.less') : t('problem.more', { count: problems.length - 1 }) }}
    </button>
  </section>
</template>
