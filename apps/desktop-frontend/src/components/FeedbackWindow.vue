<script setup lang="ts">
import { computed, ref } from 'vue';

import * as api from '../api';
import { confirm, toast } from '../composables/feedback';
import { locale, t } from '../i18n';
import ChoiceCards from './ChoiceCards.vue';
import FeedbackArt from './FeedbackArt.vue';
import ModalWindow from './ModalWindow.vue';
import Notice from './Notice.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

/** What somebody wants to tell the people who make Fogat. */
const emit = defineEmits<{ close: [] }>();

const kind = ref<api.FeedbackKind>('bug');
const text = ref('');
const sending = ref(false);
const error = ref('');

const kinds = computed(() =>
  (['bug', 'idea', 'other'] as const).map((value) => ({ value, label: t(`feedback.kind.${value}`) })),
);
/** Characters, not UTF-16 units: an emoji counts once. */
const length = computed(() => [...text.value.trim()].length);
const valid = computed(() => length.value >= api.FEEDBACK_LEAST && length.value <= api.FEEDBACK_MOST);

async function close() {
  // Closed while sending, a failure would lose what was written.
  if (sending.value) return;
  if (text.value.trim()) {
    const { confirmed } = await confirm({
      title: t('feedback.discardTitle'),
      text: t('feedback.discardText'),
      confirmLabel: t('feedback.discard'),
      danger: true,
    });
    if (!confirmed) return;
  }
  emit('close');
}

async function send() {
  if (!valid.value || sending.value) return;
  sending.value = true;
  error.value = '';
  try {
    await api.sendFeedback(kind.value, text.value.trim(), locale.value);
    toast('success', t('feedback.thanks'));
    emit('close');
  } catch (e) {
    error.value = api.errorMessage(e);
  }
  sending.value = false;
}
</script>

<template>
  <ModalWindow :title="t('feedback.title')" @close="close">
    <form class="flex min-h-0 flex-col gap-5 overflow-y-auto p-6" novalidate @submit.prevent="send">
      <p class="m-0 leading-relaxed text-secondary">{{ t('feedback.text') }}</p>

      <ChoiceCards v-model="kind" :label="t('feedback.kindLabel')" :options="kinds">
        <template #default="{ value }">
          <div class="art mb-3 overflow-hidden rounded-xl" aria-hidden="true">
            <FeedbackArt :kind="value" :animated="value === kind" />
          </div>
        </template>
      </ChoiceCards>

      <div>
        <label for="feedback-message" class="field-label">{{ t('feedback.message') }}</label>
        <textarea
          id="feedback-message"
          v-model="text"
          class="message"
          rows="5"
          :placeholder="t(`feedback.placeholder.${kind}`)"
          :readonly="sending"
          aria-describedby="feedback-count feedback-sent"
        />
        <p
          id="feedback-count"
          class="m-0 mt-1 text-right text-sm"
          :class="length > api.FEEDBACK_MOST ? 'text-red' : 'text-secondary'"
        >
          {{
            length < api.FEEDBACK_LEAST
              ? t('feedback.least', { least: api.FEEDBACK_LEAST })
              : t('feedback.count', { count: length, most: api.FEEDBACK_MOST })
          }}
        </p>
      </div>

      <p id="feedback-sent" class="m-0 text-sm text-secondary">{{ t('feedback.sent') }}</p>

      <Notice v-if="error" kind="error">{{ error }}</Notice>

      <div class="flex flex-wrap justify-end gap-2">
        <Button :disabled="sending" @click="close">{{ t('common.cancel') }}</Button>
        <Button type="colored" native-type="submit" :loading="sending" :disabled="!valid">
          {{ t('feedback.send') }}
        </Button>
      </div>
    </form>
  </ModalWindow>
</template>

<style scoped>
/* A light ring on the picture of the chosen one. */
.choice:has(:checked) .art {
  box-shadow: 0 0 0 2px var(--color-text-primary);
}
.message {
  display: block;
  box-sizing: border-box;
  width: 100%;
  resize: vertical;
  border: 1px solid var(--surface-5);
  border-radius: 0.75rem;
  background: var(--surface-4);
  padding: 0.625rem 0.75rem;
  color: var(--color-text-primary);
  font: inherit;
}
.message:focus-visible {
  outline: none;
  border-color: var(--color-brand);
}
</style>
