<script setup lang="ts">
import { FolderOpenIcon } from '@orbiont/assets';
import { open } from '@tauri-apps/plugin-dialog';
import { ref } from 'vue';

import * as api from '../api';
import type { ContentVersion, PackInfo, ProjectSummary } from '../api';
import { run } from '../composables/servers';
import { t } from '../i18n';
import ContentBrowser from './ContentBrowser.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

/** Finds a modpack, on Modrinth or on the PC, and hands over its file. */
defineProps<{
  serverId: number | null;
  serverKind?: string;
  gameVersion?: string;
  actionLabel: string;
  disabled?: boolean;
  lockedText?: string;
}>();
const emit = defineEmits<{ picked: [path: string, info: PackInfo] }>();
const working = ref<string | null>(null);

async function choose(project: ProjectSummary, version: ContentVersion) {
  working.value = project.projectId;
  await run(async () => {
    const { path, info } = await api.downloadModpack(version.id);
    emit('picked', path, { ...info, name: info.name || project.title });
  });
  working.value = null;
}

async function pickFile() {
  const path = await open({
    multiple: false,
    title: t('content.modpackPick'),
    filters: [{ name: 'Modpack (.mrpack, .zip)', extensions: ['mrpack', 'zip'] }],
  });
  if (typeof path !== 'string') return;
  working.value = 'file';
  await run(async () => emit('picked', path, await api.inspectModpack(path)));
  working.value = null;
}
</script>

<template>
  <ContentBrowser
    kind="modpack"
    :server-id="serverId"
    :server-kind="serverKind"
    :game-version="gameVersion"
    :working="working"
    :locked="disabled"
    :locked-text="lockedText"
    :action-label="actionLabel"
    :search-label="t('content.searchPacks')"
    @choose="choose"
  >
    <template #actions>
      <Button :loading="working === 'file'" :disabled="disabled || working !== null" @click="pickFile">
        <FolderOpenIcon aria-hidden="true" /> {{ t('content.fromFile') }}
      </Button>
    </template>
  </ContentBrowser>
</template>
