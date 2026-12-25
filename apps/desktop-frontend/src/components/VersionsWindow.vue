<script setup lang="ts">
import { DownloadIcon } from '@orbiont/assets';
import { computed, onMounted, ref } from 'vue';

import * as api from '../api';
import type { ContentKind, ContentVersion, ProjectSummary } from '../api';
import { formatDate, formatNumber, formatSize, t } from '../i18n';
import ModalWindow from './ModalWindow.vue';
import Notice from './Notice.vue';
import ProjectIcon from './ProjectIcon.vue';
import Switch from './Switch.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

/** Which version of a project to install: nothing happens until one is chosen. */
const props = defineProps<{
  project: ProjectSummary;
  kind: ContentKind;
  serverId: number | null;
  /** The one that has to match, if any. */
  gameVersion: string | null;
  actionLabel: string;
  locked?: boolean;
  lockedText?: string;
}>();
const emit = defineEmits<{ close: []; choose: [version: ContentVersion] }>();

const versions = ref<ContentVersion[] | null>(null);
const error = ref('');
const onlyFitting = ref(true);
const fits = (version: ContentVersion) =>
  props.gameVersion === null || version.gameVersions.includes(props.gameVersion);
const fitting = computed(() => (versions.value ?? []).filter(fits));
const shown = computed(() => (onlyFitting.value ? fitting.value : (versions.value ?? [])));
/** The newest finished one that works, which is what most people want. */
const suggested = computed(
  () => (fitting.value.find((version) => version.versionType === 'release') ?? fitting.value[0])?.id,
);

function gameText(version: ContentVersion): string {
  const list = version.gameVersions;
  return list.length > 3 ? `${list[0]} – ${list.at(-1)}` : list.join(', ');
}

async function load() {
  error.value = '';
  try {
    versions.value = await api.listContentVersions(props.serverId, props.kind, props.project.projectId);
  } catch (e) {
    error.value = api.errorMessage(e);
  }
}
onMounted(load);
</script>

<template>
  <ModalWindow :title="project.title" @close="emit('close')">
    <template #icon><ProjectIcon :url="project.iconUrl" class="size-10" /></template>
    <div class="px-6 pb-1 pt-4">
      <p class="m-0 text-secondary">{{ t('versions.text') }}</p>
      <Notice v-if="locked && lockedText" class="mt-3">{{ lockedText }}</Notice>
      <Switch
        v-if="gameVersion && versions && fitting.length < versions.length"
        v-model="onlyFitting"
        class="mt-3"
        :label="t('versions.onlyFitting', { version: gameVersion })"
      />
    </div>
    <div class="min-h-0 flex-1 overflow-y-auto px-6 pb-4">
      <Notice v-if="error" kind="error" class="my-3">
        {{ error }}
        <template #actions><Button @click="load">{{ t('common.retry') }}</Button></template>
      </Notice>
      <p v-else-if="!versions" class="text-secondary" aria-live="polite">{{ t('common.loading') }}</p>
      <p v-else-if="!shown.length" class="text-secondary">{{ t('content.noVersions') }}</p>
      <ul v-else class="m-0 list-none p-0">
        <li v-for="version in shown" :key="version.id" class="row">
          <div class="min-w-48 flex-1">
            <p class="m-0 flex flex-wrap items-center gap-2 break-all font-semibold text-contrast">
              {{ version.versionNumber }}
              <span v-if="version.id === suggested" class="tag bg-brand-highlight text-contrast">{{ t('versions.suggested') }}</span>
              <span v-if="version.versionType === 'beta' || version.versionType === 'alpha'" class="tag bg-highlight-orange text-contrast">
                {{ t(`versions.${version.versionType}`) }}
              </span>
            </p>
            <p class="m-0 mt-0.5 text-sm text-secondary" :class="fits(version) ? '' : 'text-orange'">
              Minecraft {{ gameText(version) }}
            </p>
            <p class="m-0 text-sm text-secondary">
              {{ formatDate(version.datePublished ?? '') }} ·
              {{ t('content.downloads', { count: formatNumber(version.downloads) }) }} ·
              {{ formatSize(version.size) }}
            </p>
          </div>
          <Button
            :type="version.id === suggested ? 'colored' : 'base'"
            :disabled="locked"
            :aria-label="`${actionLabel}: ${version.versionNumber}`"
            @click="emit('choose', version)"
          >
            <DownloadIcon aria-hidden="true" /> {{ actionLabel }}
          </Button>
        </li>
      </ul>
    </div>
  </ModalWindow>
</template>

<style scoped>
.tag {
  border-radius: 0.375rem;
  padding: 0 0.4rem;
  font-size: 0.75rem;
  font-weight: 700;
  line-height: 1.25rem;
}
</style>
