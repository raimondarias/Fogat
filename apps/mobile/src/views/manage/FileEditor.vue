<script setup lang="ts">
import { computed, ref, watch } from 'vue';

import SaveBar from '../../components/SaveBar.vue';
import { run } from '../../feedback';
import { inside } from '../../here';
import { t } from '../../i18n';
import { ask, link, type TextFile } from '../../link';
import { useAnswer } from './load';
import Waiting from './Waiting.vue';

const props = defineProps<{ server: number; path: string }>();
const { data, failed, load, set } = useAnswer<TextFile>(() => ({ do: 'readFile', server: props.server, path: props.path }));

/** What travels at once to a PC; in this phone nothing does. */
const LARGEST = inside.value ? 2 * 1024 ** 2 : 128 * 1024;
const draft = ref('');
/** With the line ends a text box uses. */
const saved = ref<string | null>(null);
const revision = ref('');
/** Its lines end the way Windows ends them. */
let windows = false;
const dirty = computed(() => saved.value !== null && draft.value !== saved.value);
watch(data, (now) => {
  if (!now || dirty.value) return;
  windows = now.text.includes('\r\n');
  saved.value = draft.value = now.text.replace(/\r\n?/g, '\n');
  revision.value = now.revision;
});
/** As it goes to the PC. */
const text = computed(() => (windows ? draft.value.replace(/\n/g, '\r\n') : draft.value));
const tooBig = computed(() => dirty.value && new TextEncoder().encode(text.value).length > LARGEST);

const saving = ref(false);
async function save() {
  saving.value = true;
  const [sent, kept] = [text.value, draft.value];
  await run(async () => {
    const next = (await ask({ do: 'writeFile', server: props.server, path: props.path, text: sent, revision: revision.value })) as string;
    [saved.value, revision.value] = [kept, next];
    set({ text: sent, revision: next, editable: true });
  }, t('save.done'));
  saving.value = false;
}
function undo() {
  draft.value = saved.value ?? '';
}
</script>

<template>
  <Waiting v-if="saved === null" :failed="failed" @retry="load" />
  <div v-else class="stack">
    <h2 class="path" dir="ltr">{{ path }}</h2>
    <p v-if="!data?.editable" class="card small">{{ t('files.readOnly') }}</p>
    <p v-if="tooBig" class="card small wrong" role="alert">{{ t('files.tooBig', { size: inside ? '2 MB' : '128 KB' }) }}</p>
    <textarea v-model="draft" class="field text" dir="ltr" wrap="off" autocomplete="off" autocapitalize="off" autocorrect="off" spellcheck="false" :readonly="!data?.editable || saving" :aria-label="path" />
    <SaveBar :shown="dirty" :saving="saving" :disabled="tooBig || link.phase !== 'online'" @save="save" @undo="undo" />
  </div>
</template>

<style scoped>
.path {
  overflow-wrap: anywhere;
}
.text {
  height: calc(100dvh - 17rem);
  min-height: 14rem;
  padding: 0.75rem;
  /* Not smaller than 16px: an iPhone zooms in. */
  font: 1rem/1.5 ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  white-space: pre;
  resize: none;
}
.wrong {
  color: var(--bad);
}
</style>
