<script setup lang="ts">
import { listen } from '@tauri-apps/api/event';

import { consoleHistory, sendConsoleCommand, type ConsoleLine } from '../../api';
import ConsolePane, { type ConsoleFeed } from '../../components/ConsolePane.vue';
import { useServer } from '../../composables/servers';

const props = defineProps<{ serverId: number }>();
const { state } = useServer(() => props.serverId);

const feed: ConsoleFeed = {
  listen: (tell) =>
    listen<{ serverId: number; line: ConsoleLine }>('server-console', ({ payload }) => {
      if (payload.serverId === props.serverId) tell([payload.line]);
    }),
  history: () => consoleHistory(props.serverId),
  send: (text) => sendConsoleCommand(props.serverId, text),
};
</script>

<template>
  <ConsolePane :feed="feed" :running="state?.running ?? false" :server-id="serverId" />
</template>
