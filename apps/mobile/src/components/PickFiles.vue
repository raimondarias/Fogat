<script setup lang="ts">
import { LoaderCircle, Upload } from 'lucide-vue-next';
import { ref } from 'vue';

import { run } from '../feedback';
import { formatLocale } from '../i18n';
import { withPicked } from '../picked';

/** Brings files of the phone into one of its servers. */
const props = defineProps<{ label: string; one?: boolean; disabled?: boolean; use: (paths: string[], names: string[]) => Promise<unknown>; done: (count: number) => string }>();
const input = ref<HTMLInputElement>();
const part = ref<number | null>(null);
const percent = (value: number) => new Intl.NumberFormat(formatLocale.value, { style: 'percent' }).format(value);

async function take() {
  const files = [...(input.value?.files ?? [])];
  // The same one can be picked again.
  if (input.value) input.value.value = '';
  if (!files.length) return;
  part.value = 0;
  const names = files.map((file) => file.name);
  await run(() => withPicked(files, (now) => (part.value = now), (paths) => props.use(paths, names)), props.done(files.length));
  part.value = null;
}
</script>

<template>
  <input ref="input" type="file" hidden :multiple="!one" @change="take" />
  <button type="button" class="button wide" :disabled="disabled || part !== null" :aria-busy="part !== null" @click="input?.click()">
    <LoaderCircle v-if="part !== null" class="spin" :size="20" aria-hidden="true" /><Upload v-else :size="20" aria-hidden="true" />{{ label }}<template v-if="part !== null"> · {{ percent(part) }}</template>
  </button>
</template>
