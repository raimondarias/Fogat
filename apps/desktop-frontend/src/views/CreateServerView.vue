<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue';
import { useRouter } from 'vue-router';

import {
  createServer,
  listVersions,
  errorMessage,
  ramSuggestion,
  SERVER_KINDS,
} from '../api';
import Select from '../components/Select.vue';
import { t } from '../i18n';
import { softwareIcon } from '../softwareIcons';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

const kindOptions = SERVER_KINDS.map((k) => ({ value: k, label: k, icon: softwareIcon(k) }));

const router = useRouter();
const name = ref('');
const kind = ref<string>('Paper');
const version = ref('');
const ramMb = ref<number | undefined>(undefined);
const saving = ref(false);
const formError = ref('');
const fieldErrors = ref<{ name?: string; version?: string; ram?: string }>({});

const versions = ref<string[]>([]);
const versionOptions = computed(() => versions.value.map((v) => ({ value: v, label: v })));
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

    <form class="mt-6 flex flex-col gap-5" novalidate @submit.prevent="save">
      <div class="flex gap-1 border-b border-surface-5" role="tablist" :aria-label="t('create.title')">
        <button
          type="button"
          role="tab"
          aria-selected="true"
          class="platform-tab platform-tab-active"
        >
          {{ t('create.platformJava') }}
        </button>
        <button
          type="button"
          role="tab"
          aria-selected="false"
          aria-disabled="true"
          disabled
          class="platform-tab platform-tab-disabled"
          :title="t('create.comingSoon')"
        >
          {{ t('create.platformBedrock') }}
          <span class="rounded-md bg-surface-4 px-1.5 py-0.5 text-xs font-semibold text-secondary">
            {{ t('create.comingSoon') }}
          </span>
        </button>
      </div>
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

      <div>
        <span id="label-kind" class="mb-2 block font-semibold text-contrast">
          {{ t('create.type') }}
        </span>
        <div
          class="grid grid-cols-3 gap-3"
          role="radiogroup"
          aria-labelledby="label-kind"
        >
          <button
            v-for="option in kindOptions"
            :key="option.value"
            type="button"
            role="radio"
            :aria-checked="kind === option.value"
            class="type-card"
            :class="kind === option.value ? 'type-card-selected' : ''"
            @click="kind = option.value"
          >
            <img
              v-if="option.icon"
              :src="option.icon"
              alt=""
              class="size-9 rounded-lg object-contain"
              aria-hidden="true"
            />
            <span class="font-semibold">{{ option.label }}</span>
            <svg
              v-if="kind === option.value"
              class="absolute right-2 top-2 size-4 text-brand"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              stroke-width="3"
              stroke-linecap="round"
              stroke-linejoin="round"
              aria-hidden="true"
            >
              <path d="M4 12.5l5 5L20 6.5" />
            </svg>
          </button>
        </div>
      </div>

      <div>
        <label for="field-version" class="mb-2 block font-semibold text-contrast">
          {{ t('create.version') }}
        </label>
        <Select
          id="field-version"
          v-model="version"
          :options="versionOptions"
          :disabled="loadingVersions || versions.length === 0"
        />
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

<style scoped>
.platform-tab {
  display: inline-flex;
  align-items: center;
  gap: 0.5rem;
  padding: 0.625rem 1rem;
  margin-bottom: -1px;
  border: 0;
  border-bottom: 2px solid transparent;
  background: transparent;
  color: var(--color-text-tertiary);
  font: inherit;
  font-weight: 600;
  cursor: pointer;
}
.platform-tab-active {
  border-bottom-color: var(--color-brand);
  color: var(--color-text-primary);
}
.platform-tab-disabled {
  opacity: 0.55;
  cursor: not-allowed;
}
.type-card {
  position: relative;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 0.5rem;
  padding: 1rem 0.5rem;
  border-radius: 1rem;
  border: 1px solid var(--surface-5);
  background: var(--surface-2);
  color: var(--color-text-default);
  font: inherit;
  cursor: pointer;
  transition:
    border-color 0.15s ease,
    background-color 0.15s ease,
    color 0.15s ease;
}
.type-card:hover {
  border-color: var(--color-text-tertiary);
  color: var(--color-text-primary);
}
.type-card:focus-visible {
  outline: none;
  box-shadow: 0 0 0 4px var(--brand-shadow);
}
.type-card-selected {
  border-color: var(--color-brand);
  background: var(--surface-4);
  color: var(--color-text-primary);
}
</style>
