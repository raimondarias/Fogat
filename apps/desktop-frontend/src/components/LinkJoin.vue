<script setup lang="ts">
import { computed, ref, watch } from 'vue';

import * as api from '../api';
import { privateValue } from '../composables/privacy';
import { formatDate, t, type TextKey } from '../i18n';
import { softwareIcon } from '../softwareIcons';
import ModalWindow from './ModalWindow.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

/** An invitation link that somebody sent: what it offers, and accepting it. */
const props = defineProps<{ account: string }>();
const emit = defineEmits<{ close: []; taken: [list: api.SharedList, id: string] }>();

const link = ref('');
const offer = ref<api.SharedOffer | null>(null);
const problem = ref('');
const working = ref(false);
watch(link, () => {
  offer.value = null;
  problem.value = '';
});
const mayText = computed(() => offer.value?.may.map((what) => t(`access.may.${what}` as TextKey)).join(', '));

async function next() {
  if (!link.value.trim() || working.value) return;
  working.value = true;
  problem.value = '';
  try {
    if (offer.value) {
      const { taken, ...list } = await api.sharedTake(props.account, link.value);
      emit('taken', list, taken);
    } else {
      const text = link.value;
      const found = await api.sharedOffer(text);
      if (text === link.value) offer.value = found;
    }
  } catch (error) {
    problem.value = api.errorMessage(error);
  }
  working.value = false;
}
</script>

<template>
  <ModalWindow :title="t('shared.haveLink')" @close="emit('close')">
    <form class="flex flex-col gap-5 p-6" novalidate @submit.prevent="next">
      <div>
        <label for="join-link" class="field-label">{{ t('access.linkReady') }}</label>
        <Input id="join-link" v-model="link" wrapper-class="w-full" placeholder="https://app.xero.lol/#join=…" autocomplete="off" :maxlength="120" :error="Boolean(problem)" aria-describedby="join-hint" />
        <p v-if="problem" class="field-error" role="alert">{{ problem }}</p>
        <p id="join-hint" class="field-hint">{{ t('shared.linkHint') }}</p>
      </div>
      <div v-if="offer" class="flex items-center gap-4 rounded-xl bg-surface-2 p-4" aria-live="polite">
        <img :src="softwareIcon(offer.kind)" alt="" class="size-10 shrink-0 object-contain" />
        <div class="min-w-0 flex-1">
          <p class="m-0 text-sm text-secondary">{{ t('shared.invites', { name: privateValue(offer.host) }) }}</p>
          <p class="m-0 break-words font-semibold text-contrast" dir="auto">{{ offer.name }}</p>
          <p class="m-0 text-sm text-secondary">
            {{ mayText ? `${t('shared.may')} ${mayText}` : t('shared.onlyLook') }}<template v-if="offer.until"> · {{ t('access.ends', { date: formatDate(new Date(offer.until * 1000).toISOString()) }) }}</template>
          </p>
        </div>
      </div>
      <footer class="flex justify-end gap-2">
        <Button @click="emit('close')">{{ t('common.cancel') }}</Button>
        <Button type="colored" native-type="submit" :loading="working" :disabled="!link.trim() || working">{{ t(offer ? 'shared.accept' : 'shared.linkSee') }}</Button>
      </footer>
    </form>
  </ModalWindow>
</template>
