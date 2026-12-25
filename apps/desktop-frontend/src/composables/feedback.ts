import { onBeforeUnmount, ref, shallowRef } from 'vue';
import { useRouter } from 'vue-router';

import { t } from '../i18n';

export interface Toast {
  id: number;
  kind: 'success' | 'error';
  text: string;
}

export const toasts = ref<Toast[]>([]);
let nextId = 0;

export function dismissToast(id: number): void {
  toasts.value = toasts.value.filter((toast) => toast.id !== id);
}

/** Errors stay until dismissed; confirmations go away by themselves. */
export function toast(kind: Toast['kind'], text: string): void {
  const id = nextId++;
  toasts.value = [...toasts.value.slice(-3), { id, kind, text }];
  if (kind === 'success') setTimeout(() => dismissToast(id), 4000);
}

export interface ConfirmRequest {
  title: string;
  text: string;
  confirmLabel: string;
  danger?: boolean;
  /** Optional checkbox; its value comes back in the answer. */
  option?: string;
  /** Whether that checkbox starts checked. */
  optionOn?: boolean;
  /** Asks for a text; it comes back in the answer. */
  input?: { label: string; value: string; optional?: boolean };
}

export interface ConfirmAnswer {
  confirmed: boolean;
  option: boolean;
  text: string;
}

export const confirmRequest = shallowRef<
  (ConfirmRequest & { resolve: (answer: ConfirmAnswer) => void }) | null
>(null);

export function confirm(request: ConfirmRequest): Promise<ConfirmAnswer> {
  confirmRequest.value?.resolve({ confirmed: false, option: false, text: '' });
  return new Promise((resolve) => {
    confirmRequest.value = { ...request, resolve };
  });
}

/** Asks for a text. Returns `null` when cancelled or left empty. */
export async function ask(request: {
  title: string;
  label: string;
  value?: string;
  confirmLabel: string;
}): Promise<string | null> {
  const { confirmed, text } = await confirm({
    title: request.title,
    text: '',
    confirmLabel: request.confirmLabel,
    input: { label: request.label, value: request.value ?? '' },
  });
  return confirmed && text.trim() ? text.trim() : null;
}

/** Asks before leaving a page with unsaved changes. */
export function guardUnsaved(dirty: () => boolean): { canLeave: () => Promise<boolean> } {
  let allowed = false;
  const canLeave = async () => {
    if (!dirty()) return true;
    const { confirmed } = await confirm({
      title: t('unsaved.title'),
      text: t('unsaved.text'),
      confirmLabel: t('unsaved.leave'),
      danger: true,
    });
    return confirmed;
  };
  // Not the per-route guards: the sections of a server share one route.
  const stop = useRouter().beforeEach(async () => {
    if (allowed) return true;
    const leave = await canLeave();
    if (leave && dirty()) {
      // It was accepted once: the redirects that follow do not ask again.
      allowed = true;
      setTimeout(() => (allowed = false));
    }
    return leave;
  });
  onBeforeUnmount(stop);
  return {
    canLeave: async () => {
      const leave = await canLeave();
      if (leave && dirty()) {
        allowed = true;
        setTimeout(() => (allowed = false), 500);
      }
      return leave;
    },
  };
}
