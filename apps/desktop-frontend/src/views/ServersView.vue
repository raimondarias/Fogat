<script setup lang="ts">
import { ServerIcon } from '@orbiont/assets';
import { onMounted, ref } from 'vue';
import { RouterLink, useRouter } from 'vue-router';

import {
  importServer,
  listServers,
  errorMessage,
  SERVER_KINDS,
  type ServerRecord,
} from '../api';
import Select from '../components/Select.vue';
import { locale, t } from '../i18n';
import { softwareIcon } from '../softwareIcons';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

const router = useRouter();
const servers = ref<ServerRecord[]>([]);
const loading = ref(true);
const error = ref('');

const kindOptions = SERVER_KINDS.map((k) => ({ value: k, label: k, icon: softwareIcon(k) }));

// Import an existing server (copies the folder, original untouched).
const sourcePath = ref('');
const importName = ref('');
const importKind = ref<string>('Paper');
const importVersion = ref('');
const importRam = ref<number | undefined>(undefined);
const importing = ref(false);
const importError = ref('');

function readableDate(iso: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return iso;
  return new Intl.DateTimeFormat(locale.value === 'en' ? 'en-US' : 'es-ES', {
    dateStyle: 'medium',
  }).format(date);
}

async function load() {
  loading.value = true;
  error.value = '';
  try {
    servers.value = await listServers();
  } catch (e) {
    error.value = t('servers.loadError', { error: errorMessage(e) });
  } finally {
    loading.value = false;
  }
}

async function doImport() {
  importError.value = '';
  if (!sourcePath.value.trim() || !importName.value.trim()) return;
  importing.value = true;
  try {
    await importServer(
      {
        name: importName.value.trim(),
        kind: importKind.value,
        version: importVersion.value.trim(),
        ramMb: importRam.value as number,
      },
      sourcePath.value.trim(),
    );
    sourcePath.value = '';
    importName.value = '';
    importVersion.value = '';
    importRam.value = undefined;
    await load();
  } catch (e) {
    importError.value = t('import.error', { error: errorMessage(e) });
  } finally {
    importing.value = false;
  }
}

onMounted(load);
</script>

<template>
  <section>
    <h1 class="m-0 text-2xl font-bold text-contrast">{{ t('servers.title') }}</h1>

    <p v-if="loading" class="text-secondary" aria-live="polite">{{ t('servers.loading') }}</p>

    <div
      v-else-if="error"
      role="alert"
      class="mt-6 flex flex-wrap items-center gap-3 rounded-xl border border-red bg-highlight-red px-4 py-3"
    >
      <span class="min-w-0 flex-1">{{ error }}</span>
      <Button @click="load">{{ t('common.retry') }}</Button>
    </div>

    <div
      v-else-if="servers.length === 0"
      class="mt-10 flex flex-col items-center gap-3 rounded-2xl border border-surface-5 bg-surface-2 px-6 py-14 text-center"
    >
      <ServerIcon class="size-16 text-secondary" aria-hidden="true" />
      <h2 class="m-0 text-lg font-bold text-contrast">{{ t('servers.emptyTitle') }}</h2>
      <p class="m-0 max-w-md text-secondary">{{ t('servers.emptyHint') }}</p>
      <Button type="colored" color="brand" class="mt-2" @click="router.push('/create')">
        {{ t('servers.createButton') }}
      </Button>
    </div>

    <ul
      v-else
      class="m-0 mt-6 grid list-none grid-cols-[repeat(auto-fill,minmax(280px,1fr))] gap-4 p-0"
    >
      <li
        v-for="server in servers"
        :key="server.id"
        class="rounded-2xl border border-surface-5 bg-surface-2 p-5"
      >
        <h2 class="m-0 break-words text-lg font-bold text-contrast">
          <RouterLink
            :to="`/server/${server.id}`"
            :aria-label="`${t('servers.open')}: ${server.name}`"
            class="text-inherit no-underline hover:underline"
          >
            {{ server.name }}
          </RouterLink>
        </h2>
        <p class="mt-3 flex flex-wrap gap-2">
          <span class="inline-flex items-center gap-1.5 rounded-lg bg-surface-4 px-2 py-1 text-sm font-semibold">
            <img
              v-if="softwareIcon(server.kind)"
              :src="softwareIcon(server.kind)"
              alt=""
              class="size-4 rounded-[3px] object-contain"
              aria-hidden="true"
            />
            {{ server.kind }}
          </span>
          <span class="rounded-lg bg-surface-4 px-2 py-1 text-sm font-semibold">
            {{ t('servers.version', { value: server.version }) }}
          </span>
          <span class="rounded-lg bg-surface-4 px-2 py-1 text-sm font-semibold">
            {{ t('servers.ram', { value: server.ramMb }) }}
          </span>
          <span
            class="rounded-lg px-2 py-1 text-sm font-semibold"
            :class="server.installed ? 'bg-green text-surface-1' : 'bg-surface-3 text-secondary'"
          >
            {{ server.installed ? t('servers.installedBadge') : t('servers.notInstalledBadge') }}
          </span>
        </p>
        <p class="m-0 mt-3 text-sm text-secondary">
          {{ t('servers.created', { value: readableDate(server.createdAt) }) }}
        </p>
      </li>
    </ul>

    <!-- Import an existing server -->
    <div class="mt-12 max-w-xl rounded-2xl border border-surface-5 bg-surface-2 p-6">
      <h2 class="m-0 text-lg font-bold text-contrast">{{ t('import.title') }}</h2>
      <p class="text-secondary">{{ t('import.hint') }}</p>
      <form class="mt-4 flex flex-col gap-4" novalidate @submit.prevent="doImport">
        <div>
          <label for="import-path" class="mb-2 block font-semibold text-contrast">
            {{ t('import.path') }}
          </label>
          <Input
            id="import-path"
            v-model="sourcePath"
            wrapper-class="w-full"
            :placeholder="t('import.pathPlaceholder')"
            :clear-label="t('common.clearInput')"
            clearable
            required
          />
        </div>
        <div>
          <label for="import-name" class="mb-2 block font-semibold text-contrast">
            {{ t('create.name') }}
          </label>
          <Input
            id="import-name"
            v-model="importName"
            wrapper-class="w-full"
            :placeholder="t('create.namePlaceholder')"
            required
          />
        </div>
        <div class="grid grid-cols-2 gap-4">
          <div>
            <label for="import-kind" class="mb-2 block font-semibold text-contrast">
              {{ t('create.type') }}
            </label>
            <Select id="import-kind" v-model="importKind" :options="kindOptions" />
          </div>
          <div>
            <label for="import-version" class="mb-2 block font-semibold text-contrast">
              {{ t('create.version') }}
            </label>
            <Input
              id="import-version"
              v-model="importVersion"
              wrapper-class="w-full"
              placeholder="1.21.4"
            />
          </div>
        </div>
        <div>
          <label for="import-ram" class="mb-2 block font-semibold text-contrast">
            {{ t('create.ram') }}
          </label>
          <Input
            id="import-ram"
            v-model="importRam"
            wrapper-class="w-full"
            type="number"
            inputmode="numeric"
            :min="1"
            :placeholder="t('create.ramPlaceholder')"
          />
        </div>
        <p
          v-if="importError"
          role="alert"
          class="m-0 rounded-xl border border-red bg-highlight-red px-4 py-3"
        >
          {{ importError }}
        </p>
        <div>
          <Button
            type="colored"
            color="brand"
            native-type="submit"
            :loading="importing"
            :disabled="
              importing ||
              !sourcePath.trim() ||
              !importName.trim() ||
              !importVersion.trim() ||
              !importRam ||
              importRam <= 0
            "
          >
            {{ importing ? t('import.importing') : t('import.importButton') }}
          </Button>
        </div>
      </form>
    </div>
  </section>
</template>
