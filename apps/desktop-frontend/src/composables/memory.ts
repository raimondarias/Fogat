import { ref } from 'vue';

import { memoryInfo, type MemoryInfo } from '../api';

/** Memory of this PC; it does not change while Fogat is open. */
export const memory = ref<MemoryInfo | null>(null);
let request: Promise<MemoryInfo | null> | undefined;

export function loadMemory(): Promise<MemoryInfo | null> {
  request ??= memoryInfo()
    .catch(() => null)
    .then((info) => (memory.value = info));
  return request;
}
