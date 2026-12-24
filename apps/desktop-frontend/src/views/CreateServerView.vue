<script setup lang="ts">
import { ChevronDownIcon } from '@orbiont/assets';
import { onMounted, ref, watch } from 'vue';
import { useRouter } from 'vue-router';

import {
  createServer,
  listVersions,
  errorMessage,
  ramSuggestion,
  SERVER_KINDS,
} from '../api';
import { t } from '../i18n';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

const router = useRouter();
const name = ref('');
const kind = ref<string>('Paper');
const version = ref('');
const ramMb = ref<number | undefined>(undefined);
const saving = ref(false);
const formError = ref('');
const fieldErrors = ref<{ name?: string; version?: string; ram?: string }>({});

const versions = ref<string[]>([]);
const loadingVersions = ref(false);
const versionsError = ref('');
const suggestedRam = ref<number | null>(null);

async function loadVersions() {
  loadingVersions.value = true;
  versionsError.value = '';
  try {
    versions.value = await listVersions(kind.value);
    if (!versions.value.includes(version.value)) {
      version.value = versions.value[0] ?? '';
    }
  } catch (e) {
    versions.value = [];
    versionsError.value = t('create.versionsError', { error: errorMessage(e) });
  } finally {
    loadingVersions.value = false;
  }
}

watch(kind, loadVersions);

onMounted(async () => {
  await loadVersions();
  try {
    suggestedRam.value = await ramSuggestion();
  } catch {
    suggestedRam.value = null;
  }
});

async function save() {
  fieldErrors.value = {};
  formError.value = '';
  if (!name.value.trim()) fieldErrors.value.name = t('create.errorName');
  if (!version.value.trim()) fieldErrors.value.version = t('create.errorVersion');
  if (!ramMb.value || !Number.isInteger(ramMb.value) || ramMb.value <= 0) {
    fieldErrors.value.ram = t('create.errorRam');
  }
  if (Object.keys(fieldErrors.value).length > 0) return;

  saving.value = true;
  try {
    await createServer({
      name: name.value.trim(),
      kind: kind.value,
      version: version.value.trim(),
      ramMb: ramMb.value as number,
    });
    await router.push('/');
  } catch (error) {
    formError.value = t('create.errorSave', { error: errorMessage(error) });
  } finally {
    saving.value = false;
  }
}
</script>

<template>
  <section class="max-w-xl">
    <h1 class="m-0 text-2xl font-bold text-contrast">{{ t('create.title') }}</h1>

    <p role="note" class="mt-5 rounded-xl border border-surface-5 bg-surface-3 px-4 py-3 text-secondary">
      {{ t('create.notice') }}
    </p>

    <form class="mt-6 flex flex-col gap-5" novalidate @submit.prevent="save">
      <div>
        <label for="field-name" class="mb-2 block font-semibold text-contrast">
          {{ t('create.name') }}
        </label>
        <Input
          id="field-name"
          v-model="name"
          wrapper-class="w-full"
          :placeholder="t('create.namePlaceholder')"
          :clear-label="t('common.clearInput')"
          clearable
          :error="Boolean(fieldErrors.name)"
          required
        />
        <p v-if="fieldErrors.name" class="m-0 mt-2 text-sm text-red" role="alert">
          {{ fieldErrors.name }}
        </p>
      </div>

      <div class="grid grid-cols-2 gap-5">
        <div>
          <label for="field-kind" class="mb-2 block font-semibold text-contrast">
            {{ t('create.type') }}
          </label>
          <div class="relative">
            <select id="field-kind" v-model="kind" class="field-select">
              <option v-for="kind in SERVER_KINDS" :key="kind" :value="kind">{{ kind }}</option>
            </select>
            <ChevronDownIcon
              class="pointer-events-none absolute right-3 top-1/2 size-5 -translate-y-1/2 text-secondary"
              aria-hidden="true"
            />
          </div>
        </div>

        <div>
          <label for="field-version" class="mb-2 block font-semibold text-contrast">
            {{ t('create.version') }}
          </label>
          <div class="relative">
            <select
              id="field-version"
              v-model="version"
              class="field-select"
              :disabled="loadingVersions || versions.length === 0"
            >
              <option v-for="v in versions" :key="v" :value="v">{{ v }}</option>
            </select>
            <ChevronDownIcon
              class="pointer-events-none absolute right-3 top-1/2 size-5 -translate-y-1/2 text-secondary"
              aria-hidden="true"
            />
          </div>
          <p v-if="loadingVersions" class="m-0 mt-2 text-sm text-secondary" aria-live="polite">
            {{ t('create.versionsLoading') }}
          </p>
          <template v-else-if="versionsError">
            <p class="m-0 mt-2 text-sm text-red" role="alert">{{ versionsError }}</p>
            <Button size="sm" class="mt-2" @click="loadVersions">
              {{ t('common.retry') }}
            </Button>
          </template>
          <p v-if="fieldErrors.version" class="m-0 mt-2 text-sm text-red" role="alert">
            {{ fieldErrors.version }}
          </p>
        </div>
      </div>

      <div>
        <label for="field-ram" class="mb-2 block font-semibold text-contrast">
          {{ t('create.ram') }}
        </label>
        <Input
          id="field-ram"
          v-model="ramMb"
          wrapper-class="w-full"
          type="number"
          inputmode="numeric"
          :min="1"
          :placeholder="t('create.ramPlaceholder')"
          :error="Boolean(fieldErrors.ram)"
          required
        />
        <p v-if="fieldErrors.ram" class="m-0 mt-2 text-sm text-red" role="alert">
          {{ fieldErrors.ram }}
        </p>
        <p v-else-if="suggestedRam" class="m-0 mt-2 flex flex-wrap items-center gap-2 text-sm text-secondary">
          <span>{{ t('create.ramSuggestion', { value: suggestedRam }) }}</span>
          <Button size="sm" @click="ramMb = suggestedRam">
            {{ t('create.useSuggestion') }}
          </Button>
        </p>
      </div>

      <p
        v-if="formError"
        role="alert"
        class="m-0 rounded-xl border border-red bg-highlight-red px-4 py-3"
      >
        {{ formError }}
      </p>

      <div>
        <Button
          type="colored"
          color="brand"
          native-type="submit"
          :loading="saving"
          :disabled="saving || loadingVersions"
        >
          {{ saving ? t('create.saving') : t('create.submit') }}
        </Button>
      </div>
    </form>
  </section>
</template>
