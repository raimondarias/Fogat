import { onMounted, onUnmounted, ref, shallowRef } from 'vue';

import { problem } from '../../i18n';
import { ask, onWelcome, type Request } from '../../link';

/** Something asked to the PC when the page opens, and again when the connection is back. */
export function useAnswer<T>(request: () => Request) {
  const data = shallowRef<T | null>(null);
  const failed = ref('');
  /** Only the latest answer counts. */
  let round = 0;
  async function load() {
    const mine = ++round;
    try {
      const answer = (await ask(request())) as T;
      if (mine === round) [data.value, failed.value] = [answer, ''];
    } catch (error) {
      // What is already on screen is worth more than the problem.
      if (mine === round && !data.value) failed.value = problem(error);
    }
  }
  function set(value: T) {
    round++;
    data.value = value;
  }
  onMounted(load);
  onUnmounted(onWelcome(() => void load()));
  return { data, failed, load, set };
}
