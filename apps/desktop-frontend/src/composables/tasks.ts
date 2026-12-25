import { computed, reactive, ref } from 'vue';

import * as api from '../api';
import { t, tBackend } from '../i18n';
import { progress } from './servers';

/** Whether Fogat backs up by itself before a change. Follows the settings. */
export const autoBackups = ref(false);
/** Adds to a warning that a backup comes first, only when it is true. */
export const withBackup = (text: string) => (autoBackups.value ? `${t('backups.first')} ${text}` : text);

/** Something that takes a while, shown in a corner until it ends. */
export interface Task {
  id: number;
  serverId: number;
  title: string;
  /** Icon of a Modrinth project; `null` for a generic one. */
  icon: string | null;
  state: 'running' | 'done' | 'error';
  /** How it ended. */
  text: string;
}

export const tasks = ref<Task[]>([]);
let nextId = 0;

export function dismissTask(id: number): void {
  tasks.value = tasks.value.filter((task) => task.id !== id);
}

/** "Downloading… 40%" is a step and its percentage. */
export function splitProgress(message: string): { step: string; percent: number | null } {
  const text = tBackend(message);
  const found = /\s*(\d+)\s?%$/.exec(text);
  if (!found) return { step: text, percent: null };
  return { step: text.slice(0, found.index), percent: Math.min(100, Number(found[1])) };
}

/** Step and percentage of what a server is doing now. */
export function useProgress(serverId: () => number) {
  const now = computed(() => splitProgress(progress.value[serverId()] ?? ''));
  return { step: computed(() => now.value.step), percent: computed(() => now.value.percent) };
}

/** Runs something showing its progress. Returns whether it worked. */
export async function runTask(
  options: { serverId: number; title: string; icon?: string | null; done: () => string },
  action: () => Promise<unknown>,
): Promise<boolean> {
  const task = reactive<Task>({
    id: nextId++,
    serverId: options.serverId,
    title: options.title,
    icon: options.icon ?? null,
    state: 'running',
    text: '',
  });
  tasks.value = [...tasks.value.filter((other) => other.state === 'running'), task];
  delete progress.value[options.serverId];
  try {
    await action();
    task.text = options.done();
    task.state = 'done';
    setTimeout(() => dismissTask(task.id), 5000);
    return true;
  } catch (error) {
    task.text = api.errorMessage(error);
    task.state = 'error';
    return false;
  } finally {
    delete progress.value[options.serverId];
  }
}
