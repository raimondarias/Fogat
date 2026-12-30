<script setup lang="ts">
import { FolderOpenIcon } from '@orbiont/assets';
import { open } from '@tauri-apps/plugin-dialog';
import { computed, onBeforeUnmount, ref } from 'vue';
import { useRouter } from 'vue-router';

import * as api from '../api';
import type { ContentVersion, PackInfo, ProjectSummary } from '../api';
import { dismissTasksOf } from '../composables/tasks';
import { discardPack, downloadPack, packs, type PackDownload } from '../composables/modpacks';
import { run } from '../composables/servers';
import { t } from '../i18n';
import ContentBrowser from './ContentBrowser.vue';
import ProjectIcon from './ProjectIcon.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

/** Finds a modpack, on Modrinth or on the PC, and hands over its file. */
const props = defineProps<{
  serverId: number | null;
  serverKind?: string;
  gameVersion?: string;
  actionLabel: string;
  disabled?: boolean;
  lockedText?: string;
}>();
const emit = defineEmits<{ picked: [path: string, info: PackInfo, downloadId?: number] }>();
const router = useRouter();
const working = ref<string | null>(null);
/** The ones chosen here before, for this server or for a new one. */
const mine = computed(() => packs.value.filter((pack) => pack.serverId === props.serverId));
const ready = computed(() => mine.value.filter((pack) => pack.file));
const downloading = computed(() => mine.value.some((pack) => !pack.file));
let here = true;
onBeforeUnmount(() => (here = false));

function use(pack: PackDownload) {
  if (!pack.file) return;
  dismissTasksOf(pack.id);
  emit('picked', pack.file.path, pack.file.info, pack.id);
}

/** It goes on if this page is left; if not, the next step comes by itself. */
async function choose(project: ProjectSummary, version: ContentVersion) {
  working.value = project.projectId;
  const { serverId } = props;
  const pack = await downloadPack(project, version, serverId, {
    label: serverId === null ? t('servers.create') : t('modpack.see'),
    run: (id) => router.push(serverId === null ? `/create?pack=${id}` : `/server/${serverId}?tab=content&section=modpack`),
  });
  working.value = null;
  if (pack && here && !props.disabled) use(pack);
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
  <ul v-if="ready.length" class="m-0 mb-4 flex list-none flex-col gap-3 p-0">
    <li v-for="pack in ready" :key="pack.id" class="panel flex flex-wrap items-center gap-3 !p-4">
      <ProjectIcon :url="pack.icon" class="size-11" />
      <div class="min-w-40 flex-1">
        <p class="m-0 break-words font-bold text-contrast" dir="auto">{{ pack.title }}</p>
        <p class="m-0 text-sm text-secondary">{{ t('modpack.ready') }}</p>
      </div>
      <Button :disabled="disabled" @click="discardPack(pack.id)">{{ t('modpack.discard') }}</Button>
      <Button type="colored" :disabled="disabled" :title="disabled ? lockedText : undefined" @click="use(pack)">{{ actionLabel }}</Button>
    </li>
  </ul>
  <ContentBrowser
    kind="modpack"
    :server-id="serverId"
    :server-kind="serverKind"
    :game-version="gameVersion"
    :working="working ?? (downloading ? 'other' : null)"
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
