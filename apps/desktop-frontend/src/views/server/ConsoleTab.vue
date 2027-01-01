<script setup lang="ts">
import { listen } from '@tauri-apps/api/event';
import { onUnmounted } from 'vue';

import { consoleHistory, farAsk, sendConsoleCommand, type ConsoleLine } from '../../api';
import ConsolePane, { type ConsoleFeed } from '../../components/ConsolePane.vue';
import { may } from '../../composables/devices';
import { useServer } from '../../composables/servers';
import { deviceOf, isFar, serverOf } from '../../farCalls';

const props = defineProps<{ serverId: number }>();
const { state } = useServer(() => props.serverId);

const far = isFar(props.serverId);
const [device, server] = [deviceOf(props.serverId), serverOf(props.serverId)];
/** The other device only sends the lines while someone is looking. */
const farFeed: Pick<ConsoleFeed, 'listen'> = {
  listen: (tell) =>
    listen<{ device: number; server: number; lines: ConsoleLine[] }>('far-console', ({ payload }) => {
      if (payload.device === device && payload.server === server) tell(payload.lines);
    }),
};
onUnmounted(() => {
  if (far) void farAsk(device, { do: 'leaveConsole' }).catch(() => {});
});

const feed: ConsoleFeed = {
  listen: (tell) =>
    listen<{ serverId: number; line: ConsoleLine }>('server-console', ({ payload }) => {
      if (payload.serverId === props.serverId) tell([payload.line]);
    }),
  history: () => consoleHistory(props.serverId),
  send: (text) => sendConsoleCommand(props.serverId, text),
  ...(far ? farFeed : {}),
};
</script>

<template>
  <ConsolePane :feed="feed" :running="state?.running ?? false" :server-id="far ? undefined : serverId" :silent="!may(serverId, 'command')" />
</template>
