<script setup lang="ts">
import { ref, watch } from 'vue';

import type { Server } from '../../link';
import { route } from '../../route';
import FileEditor from './FileEditor.vue';
import FolderList from './FolderList.vue';

defineProps<{ server: Server }>();
const top = ref<HTMLElement>();
watch(
  () => [route.folder, route.file],
  () => top.value?.closest('main')?.scrollTo(0, 0),
);
</script>

<template>
  <div ref="top">
    <FileEditor v-if="route.file" :key="route.file" :server="server.id" :path="route.file" />
    <FolderList v-else :key="`/${route.folder}`" :server="server" :folder="route.folder" />
  </div>
</template>
