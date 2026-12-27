<script setup lang="ts">
import { CopyIcon, HeartHandshakeIcon, MoreVerticalIcon, PencilIcon, TrashIcon, UploadIcon } from '@orbiont/assets';
import { computed, ref } from 'vue';
import { useRouter } from 'vue-router';

import { useServerActions } from '../composables/serverActions';
import { t, type TextKey } from '../i18n';
import DuplicateWindow from './DuplicateWindow.vue';
import HostingWindow from './HostingWindow.vue';
import MenuButton, { type MenuItem } from './MenuButton.vue';
import RenameWindow from './RenameWindow.vue';

/** The three dots of a server, with the windows they open. */
const props = defineProps<{ serverId: number }>();
const { record, moving, duplicateBlocked, deleteBlocked, hostingBlocked, duplicating, hosting, openHosting, remove } =
  useServerActions(() => props.serverId);
const renaming = ref(false);
const router = useRouter();
const invite = () => void router.push({ path: `/server/${props.serverId}`, query: { tab: 'friends' } });

const blocked = (why: TextKey | undefined) => ({ disabled: why !== undefined, title: why && t(why) });
const items = computed<MenuItem[]>(() => [
  { label: t('invite.title'), icon: HeartHandshakeIcon, action: invite },
  { label: t('serverMenu.rename'), icon: PencilIcon, action: () => (renaming.value = true) },
  { label: t('duplicate.button'), icon: CopyIcon, action: () => (duplicating.value = true), ...blocked(duplicateBlocked.value) },
  { label: t(moving.value ? 'hosting.see' : 'hosting.title'), icon: UploadIcon, action: openHosting, ...blocked(hostingBlocked.value) },
  { label: t('serverMenu.delete'), icon: TrashIcon, action: remove, danger: true, separated: true, ...blocked(deleteBlocked.value) },
]);
</script>

<template>
  <MenuButton boxed :label="t('serverMenu.label', { name: record?.name ?? '' })" :items="items">
    <MoreVerticalIcon aria-hidden="true" />
  </MenuButton>
  <RenameWindow v-if="renaming && record" :server="record" @close="renaming = false" />
  <DuplicateWindow v-if="duplicating && record" :server="record" @close="duplicating = false" />
  <HostingWindow v-if="hosting && record" :server="record" @close="hosting = false" />
</template>
