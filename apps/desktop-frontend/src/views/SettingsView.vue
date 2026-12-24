<script setup lang="ts">
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { open } from '@tauri-apps/plugin-dialog';
import {
  CheckIcon,
  DownloadIcon,
  FolderOpenIcon,
  SaveIcon,
  SearchIcon,
  XIcon,
} from '@orbiont/assets';
import { computed, onMounted, onUnmounted, ref } from 'vue';

import { applySettings } from '../applySettings';
import {
  detectJava,
  errorMessage,
  getSettings,
  installJava,
  listJavas,
  saveSettings,
  setJavaPath,
  type JavaInfo,
} from '../api';
import Select from '../components/Select.vue';
import { t } from '../i18n';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

const languageOptions = [
  { value: 'en', label: 'English' },
  { value: 'es', label: 'Español' },
];
const themeOptions = computed(() => [
  { value: 'dark', label: t('settings.themeDark') },
  { value: 'light', label: t('settings.themeLight') },
]);
const language = ref<'es' | 'en'>('en');
const theme = ref<'dark' | 'light'>('dark');
const serversDir = ref('');
const backupsInterval = ref<number | undefined>(undefined);
const backupsLimit = ref<number | undefined>(undefined);
const loading = ref(true);
const saving = ref(false);
const error = ref('');
const savedOk = ref(false);

async function loadSettings() {
  loading.value = true;
  error.value = '';
  try {
    const settings = await getSettings();
    language.value = settings.language === 'es' ? 'es' : 'en';
    theme.value = settings.theme === 'light' ? 'light' : 'dark';
    serversDir.value = settings.serversDir;
    backupsInterval.value = settings.backupsIntervalHours;
    backupsLimit.value = settings.backupsLimitMb;
  } catch (e) {
    error.value = t('app.settingsError', { error: errorMessage(e) });
  } finally {
    loading.value = false;
  }
}

async function save() {
  saving.value = true;
  savedOk.value = false;
  error.value = '';
  try {
    const settings = await saveSettings({
      language: language.value,
      theme: theme.value,
      serversDir: serversDir.value,
      backupsIntervalHours: backupsInterval.value ?? 0,
      backupsLimitMb: backupsLimit.value ?? 2048,
    });
    applySettings(settings);
    savedOk.value = true;
  } catch (e) {
    error.value = t('settings.errorSave', { error: errorMessage(e) });
  } finally {
    saving.value = false;
  }
}

// Java versions (25 / 21 / 17 / 8), Orbiont-style: path per version with
// Install recommended, Detect and Browse actions.
const javas = ref<JavaInfo[]>([]);
const pathDrafts = ref<Record<number, string>>({});
const installingJava = ref<number | null>(null);
const javaProgress = ref<Record<number, string>>({});
const javaErrors = ref<Record<number, string>>({});
let unlistenJava: UnlistenFn | undefined;

function replaceJavaInfo(info: JavaInfo) {
  const index = javas.value.findIndex((j) => j.major === info.major);
  if (index >= 0) javas.value[index] = info;
  else javas.value.push(info);
  pathDrafts.value[info.major] = info.configuredPath ?? info.resolvedPath ?? '';
}

async function loadJavas() {
  try {
    javas.value = await listJavas();
    for (const info of javas.value) {
      pathDrafts.value[info.major] = info.configuredPath ?? info.resolvedPath ?? '';
    }
  } catch {
    javas.value = [];
  }
}

async function installRecommended(major: number) {
  installingJava.value = major;
  delete javaErrors.value[major];
  javaProgress.value[major] = t('java.installing');
  try {
    replaceJavaInfo(await installJava(major));
  } catch (e) {
    javaErrors.value[major] = t('java.error', { major, error: errorMessage(e) });
  } finally {
    installingJava.value = null;
  }
}

async function detect(major: number) {
  delete javaErrors.value[major];
  try {
    replaceJavaInfo(await detectJava(major));
  } catch (e) {
    javaErrors.value[major] = t('java.detectError', { major, error: errorMessage(e) });
  }
}

async function savePath(major: number) {
  const raw = (pathDrafts.value[major] ?? '').trim();
  delete javaErrors.value[major];
  try {
    replaceJavaInfo(await setJavaPath(major, raw ? raw : null));
  } catch (e) {
    javaErrors.value[major] = t('java.pathError', { major, error: errorMessage(e) });
  }
}

async function browse(major: number) {
  const picked = await open({
    directory: true,
    multiple: false,
    title: t('java.directory', { major }),
  });
  if (typeof picked === 'string' && picked) {
    pathDrafts.value[major] = picked;
    await savePath(major);
  }
}

onMounted(async () => {
  await loadSettings();
  await loadJavas();
  unlistenJava = await listen<{ major: number; message: string }>(
    'java-install-progress',
    (event) => {
      javaProgress.value[event.payload.major] = event.payload.message;
    },
  );
});

onUnmounted(() => unlistenJava?.());
</script>

<template>
  <section class="max-w-xl">
    <h1 class="m-0 text-2xl font-bold text-contrast">{{ t('settings.title') }}</h1>

    <p v-if="loading" class="text-secondary" aria-live="polite">{{ t('common.loading') }}</p>

    <form v-else class="mt-6 flex flex-col gap-5" novalidate @submit.prevent="save">
      <div>
        <label for="field-language" class="mb-2 block font-semibold text-contrast">
          {{ t('settings.language') }}
        </label>
        <Select id="field-language" v-model="language" :options="languageOptions" />
      </div>

      <div>
        <label for="field-theme" class="mb-2 block font-semibold text-contrast">
          {{ t('settings.theme') }}
        </label>
        <Select id="field-theme" v-model="theme" :options="themeOptions" />
      </div>

      <div>
        <label for="field-servers-dir" class="mb-2 block font-semibold text-contrast">
          {{ t('settings.serversDir') }}
        </label>
        <Input
          id="field-servers-dir"
          v-model="serversDir"
          wrapper-class="w-full"
          :clear-label="t('common.clearInput')"
          clearable
          required
        />
        <p class="m-0 mt-2 text-sm text-secondary">{{ t('settings.serversDirHint') }}</p>
      </div>

      <h2 class="m-0 text-base font-bold text-contrast">{{ t('settings.backupsTitle') }}</h2>

      <div>
        <label for="field-backups-interval" class="mb-2 block font-semibold text-contrast">
          {{ t('settings.backupsInterval') }}
        </label>
        <Input
          id="field-backups-interval"
          v-model="backupsInterval"
          wrapper-class="w-full"
          type="number"
          inputmode="numeric"
          :min="0"
        />
      </div>

      <div>
        <label for="field-backups-limit" class="mb-2 block font-semibold text-contrast">
          {{ t('settings.backupsLimit') }}
        </label>
        <Input
          id="field-backups-limit"
          v-model="backupsLimit"
          wrapper-class="w-full"
          type="number"
          inputmode="numeric"
          :min="0"
        />
      </div>

      <p v-if="error" role="alert" class="m-0 rounded-xl border border-red bg-highlight-red px-4 py-3">
        {{ error }}
      </p>
      <p v-else-if="savedOk" aria-live="polite" class="m-0 text-green">
        {{ t('settings.saved') }}
      </p>

      <div>
        <Button type="colored" color="brand" native-type="submit" :loading="saving" :disabled="saving">
          <SaveIcon aria-hidden="true" /> {{ saving ? t('settings.saving') : t('settings.save') }}
        </Button>
      </div>
    </form>

    <div class="mt-12 border-t border-surface-5 pt-8">
      <h2 class="m-0 text-xl font-bold text-contrast">{{ t('java.title') }}</h2>
      <p class="text-secondary">{{ t('java.desc') }}</p>
      <div class="mt-5 flex flex-col gap-7">
        <div v-for="java in javas" :key="java.major">
          <label :for="`java-${java.major}`" class="mb-2 block font-semibold text-contrast">
            {{ t('java.directory', { major: java.major }) }}
          </label>
          <div class="flex items-center gap-2">
            <div class="min-w-0 flex-1">
              <Input
                :id="`java-${java.major}`"
                v-model="pathDrafts[java.major]"
                wrapper-class="w-full"
                :placeholder="t('java.pathPlaceholder')"
                @change="savePath(java.major)"
              />
            </div>
            <CheckIcon
              v-if="java.resolvedPath"
              class="size-5 shrink-0 text-green"
              aria-hidden="true"
            />
            <XIcon v-else class="size-5 shrink-0 text-red" aria-hidden="true" />
          </div>
          <div class="mt-2 flex flex-wrap gap-2">
            <Button
              size="sm"
              :loading="installingJava === java.major"
              :disabled="installingJava !== null"
              :aria-label="t('java.installMajor', { major: java.major })"
              @click="installRecommended(java.major)"
            >
              <DownloadIcon aria-hidden="true" />
              {{ t('java.installRecommended') }}
            </Button>
            <Button size="sm" :disabled="installingJava !== null" @click="detect(java.major)">
              <SearchIcon aria-hidden="true" />
              {{ t('java.detect') }}
            </Button>
            <Button size="sm" :disabled="installingJava !== null" @click="browse(java.major)">
              <FolderOpenIcon aria-hidden="true" />
              {{ t('java.browse') }}
            </Button>
          </div>
          <p v-if="installingJava === java.major" class="m-0 mt-2 text-sm text-secondary" aria-live="polite">
            {{ javaProgress[java.major] ?? t('java.installing') }}
          </p>
          <p v-else-if="javaErrors[java.major]" role="alert" class="m-0 mt-2 text-sm text-red">
            {{ javaErrors[java.major] }}
          </p>
          <p v-else-if="java.managed" class="m-0 mt-2 text-sm text-secondary">
            {{ t('java.managed') }}
          </p>
        </div>
      </div>
    </div>
  </section>
</template>
