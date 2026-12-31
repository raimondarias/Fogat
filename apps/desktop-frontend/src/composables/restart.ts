import { ref } from 'vue';

import { run, states } from './servers';
import { runTask } from './tasks';

/** The run of each server that does not have a change made since it started. */
const behind = ref<Record<number, number | null>>({});

/** After changing something that the server only reads when it starts. */
export function needsRestart(id: number): void {
  const state = states.value[id];
  if (state?.running) behind.value[id] = state.startedAt;
}

export function isBehind(id: number): boolean {
  const state = states.value[id];
  return Boolean(state?.running && id in behind.value && behind.value[id] === state.startedAt);
}

/** Runs a change showing its error, if any. */
export async function runChange(id: number, action: () => Promise<unknown>, success?: string): Promise<boolean> {
  const done = await run(action, success);
  if (done) needsRestart(id);
  return done;
}

/** The same for one that takes a while, with its progress in a corner. */
export async function runChangeTask(
  options: Parameters<typeof runTask>[0],
  action: () => Promise<unknown>,
): Promise<boolean> {
  const done = await runTask(options, action);
  if (done) needsRestart(options.serverId);
  return done;
}
