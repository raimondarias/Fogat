import { ref } from 'vue';

import { problem } from './i18n';

export interface Toast {
  id: number;
  kind: 'good' | 'bad' | 'plain';
  text: string;
}
export const toasts = ref<Toast[]>([]);
let next = 1;

export function toast(kind: Toast['kind'], text: string) {
  const id = next++;
  toasts.value = [...toasts.value.slice(-2), { id, kind, text }];
  setTimeout(() => (toasts.value = toasts.value.filter((one) => one.id !== id)), kind === 'bad' ? 6000 : 3500);
}

/** Does something and shows what went wrong. Returns whether it went well. */
export async function run(work: () => Promise<unknown>, done?: string): Promise<boolean> {
  try {
    await work();
    if (done) toast('good', done);
    return true;
  } catch (error) {
    toast('bad', problem(error));
    return false;
  }
}

export interface Question {
  title: string;
  text: string;
  yes: string;
  danger?: boolean;
  resolve: (yes: boolean) => void;
}
export const question = ref<Question | null>(null);

export const confirm = (what: Omit<Question, 'resolve'>): Promise<boolean> =>
  new Promise((resolve) => (question.value = { ...what, resolve }));
