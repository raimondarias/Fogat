<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue';

import { confirmRequest } from '../composables/feedback';
import { t } from '../i18n';
import Input from '@fogat/ui/components/base/inputs/Input.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

/** One dialog for the whole app. `<dialog>` brings focus trapping and Escape. */
const dialog = ref<HTMLDialogElement | null>(null);
const option = ref(false);
const text = ref('');
/** A text that is asked for has to be written, unless it is optional. */
const ready = computed(() => {
  const input = confirmRequest.value?.input;
  return !input || input.optional || Boolean(text.value.trim());
});

watch(confirmRequest, async (request) => {
  await nextTick();
  if (!request) return;
  option.value = request.optionOn ?? false;
  text.value = request.input?.value ?? '';
  dialog.value?.showModal();
  if (request.input) {
    // The name without its extension, ready to be typed over.
    const field = dialog.value?.querySelector<HTMLInputElement>('#confirm-input');
    const dot = text.value.lastIndexOf('.');
    field?.focus();
    field?.setSelectionRange(0, dot >= 0 ? dot : text.value.length);
  }
});

function answer(confirmed: boolean) {
  const request = confirmRequest.value;
  if (!request) return;
  confirmRequest.value = null;
  dialog.value?.close();
  request.resolve({ confirmed, option: confirmed && option.value, text: text.value });
}
</script>

<template>
  <dialog
    ref="dialog"
    class="w-[28rem] max-w-[calc(100vw-3rem)] rounded-2xl border border-solid border-surface-5 bg-surface-2 p-6 text-primary shadow-2xl"
    aria-labelledby="confirm-title"
    aria-describedby="confirm-text"
    @cancel.prevent="answer(false)"
  >
    <template v-if="confirmRequest">
      <h2 id="confirm-title" class="m-0 text-lg font-bold text-contrast">{{ confirmRequest.title }}</h2>
      <p v-if="confirmRequest.text" id="confirm-text" class="m-0 mt-2 leading-relaxed">{{ confirmRequest.text }}</p>
      <form v-if="confirmRequest.input" class="mt-4" @submit.prevent="ready && answer(true)">
        <label for="confirm-input" class="field-label">{{ confirmRequest.input.label }}</label>
        <Input id="confirm-input" v-model="text" wrapper-class="w-full" autocomplete="off" :spellcheck="false" />
      </form>
      <label v-if="confirmRequest.option" class="mt-4 flex cursor-pointer items-start gap-3">
        <input v-model="option" type="checkbox" class="check mt-[3px]" />
        <span>{{ confirmRequest.option }}</span>
      </label>
      <div class="mt-6 flex justify-end gap-2">
        <!-- Safe choice first, so Enter never confirms something destructive. -->
        <Button :autofocus="!confirmRequest.input" @click="answer(false)">{{ t('common.cancel') }}</Button>
        <Button type="colored" :color="confirmRequest.danger ? 'red' : 'brand'" :disabled="!ready" @click="answer(true)">
          {{ confirmRequest.confirmLabel }}
        </Button>
      </div>
    </template>
  </dialog>
</template>

<style scoped>
dialog::backdrop {
  background: rgb(0 0 0 / 0.6);
  animation: appear 0.15s ease-out;
}
dialog[open] {
  animation: pop 0.18s cubic-bezier(0.2, 0.9, 0.3, 1.2);
}
</style>
