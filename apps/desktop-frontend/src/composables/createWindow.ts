import { ref } from 'vue';

/** The window for a new server: closed, or open with a downloaded modpack. */
export const creatingServer = ref<{ pack: number | null } | null>(null);

export function openCreate(pack: number | null = null): void {
  creatingServer.value = { pack };
}
