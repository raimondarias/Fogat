<script setup lang="ts">
import { ArchiveIcon, CoffeeIcon, DownloadIcon, FolderIcon, FolderOpenIcon, InfoIcon, PaletteIcon, UsersIcon } from '@orbiont/assets';
import { getVersion } from '@tauri-apps/api/app';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { open } from '@tauri-apps/plugin-dialog';
import { computed, onMounted, onUnmounted, ref, watch } from 'vue';

import {
  getSettings,
  installJava,
  listJavas,
  openLogsFolder,
  saveSettings,
  setJavaPath,
  type JavaInfo,
  type Settings,
} from '../api';
import { applySettings } from '../applySettings';
import { ORIGINAL_LOOK, type Look } from '../composables/appearance';
import { guardUnsaved } from '../composables/feedback';
import { run } from '../composables/servers';
import { SETTINGS_GROUPS, settingsSection } from '../composables/settingsWindow';
import { system } from '../composables/shell';
import { t, tBackend, tn } from '../i18n';
import { LANGUAGES } from '../languages';
import PhoneIcon from '../assets/phone.svg';
import AccountSettings from './AccountSettings.vue';
import AppearanceSettings from './AppearanceSettings.vue';
import ModalWindow from './ModalWindow.vue';
import PhoneSettings from './PhoneSettings.vue';
import SaveBar from './SaveBar.vue';
import Select from './Select.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

/** Fogat's own settings, over the page that was open. */
const icons = {
  appearance: PaletteIcon,
  backups: ArchiveIcon,
  servers: FolderIcon,
  java: CoffeeIcon,
  phones: PhoneIcon,
  account: UsersIcon,
  help: InfoIcon,
};

const version = ref('');
const language = ref('en');
const look = ref<Look>({ ...ORIGINAL_LOOK });
const serversDir = ref('');
const interval = ref('0');
const limit = ref('2048');
const trashDays = ref('3');
const loading = ref(true);
const saving = ref(false);

/** Usual choices plus the saved one, in case it is a different number. */
function choices(presets: number[], current: string, label: (value: number) => string) {
  const values = new Set([...presets, Number(current)]);
  return [...values].sort((a, b) => (a === 0 && presets[0] === 0 ? -1 : b === 0 && presets[0] === 0 ? 1 : a - b)).map((v) => ({ value: String(v), label: label(v) }));
}
const intervalOptions = computed(() =>
  choices([0, -1, 1, 6, 12, 24], interval.value, (hours) => {
    if (hours === 0) return t('settings.intervalOff');
    if (hours < 0) return t('settings.intervalChanges');
    return hours === 1 ? t('settings.intervalHour') : t('settings.intervalHours', { hours });
  }),
);
const limitOptions = computed(() =>
  choices([1024, 2048, 5120, 10240, 0], limit.value, (mb) =>
    mb === 0 ? t('settings.limitNone') : mb % 1024 ? `${mb} MB` : `${mb / 1024} GB`,
  ),
);

const trashOptions = computed(() =>
  choices([0, 1, 3, 7, 14, 30], trashDays.value, (days) =>
    days === 0 ? t('settings.trashForever') : tn('settings.trashDays', days),
  ),
);

const saved = ref<Settings | null>(null);
const draft = computed<Settings>(() => ({
  language: language.value,
  ...look.value,
  serversDir: serversDir.value,
  backupsIntervalHours: Number(interval.value),
  backupsLimitMb: Number(limit.value),
  trashDays: Number(trashDays.value),
}));
const dirty = computed(
  () =>
    saved.value !== null &&
    (Object.keys(draft.value) as (keyof Settings)[]).some((key) => draft.value[key] !== saved.value?.[key]),
);
const { canLeave } = guardUnsaved(() => dirty.value);
async function close() {
  if (await canLeave()) settingsSection.value = null;
}

function show(settings: Settings) {
  saved.value = settings;
  language.value = settings.language;
  const { theme, accent, density, interfaceSize, reduceMotion } = settings;
  look.value = { theme, accent, density, interfaceSize, reduceMotion };
  serversDir.value = settings.serversDir;
  interval.value = String(settings.backupsIntervalHours);
  limit.value = String(settings.backupsLimitMb);
  trashDays.value = String(settings.trashDays);
}
const reset = () => saved.value && show(saved.value);

// Language and appearance are seen before saving them; leaving puts them back.
watch([language, look], () => saved.value && applySettings(draft.value));
onUnmounted(() => saved.value && applySettings(saved.value));

const loadSettings = () =>
  run(async () => {
    show(await getSettings());
    loading.value = false;
  });

async function save() {
  saving.value = true;
  await run(async () => show(await saveSettings(draft.value)), t('settings.saved'));
  saving.value = false;
}

async function browseServersDir() {
  const picked = await open({ directory: true, multiple: false, title: t('settings.serversDir') });
  if (typeof picked === 'string') serversDir.value = picked;
}

const javas = ref<JavaInfo[]>([]);
const installingJava = ref<number | null>(null);
const javaProgress = ref('');
let unlisten: UnlistenFn | undefined;

const loadJavas = () =>
  run(async () => {
    javas.value = await listJavas();
  });

async function installJavaNow(major: number) {
  installingJava.value = major;
  javaProgress.value = '';
  await run(() => installJava(major), t('java.installed', { major }));
  installingJava.value = null;
  await loadJavas();
}

async function browseJava(major: number) {
  const picked = await open({
    directory: true,
    multiple: false,
    title: t('java.chooseMajor', { major }),
  });
  if (typeof picked !== 'string') return;
  await run(() => setJavaPath(major, picked), t('settings.saved'));
  await loadJavas();
}

onMounted(async () => {
  getVersion().then((value) => (version.value = value), () => undefined);
  await Promise.all([loadSettings(), loadJavas()]);
  unlisten = await listen<{ message: string }>('java-install-progress', ({ payload }) => {
    javaProgress.value = payload.message;
  });
});
onUnmounted(() => unlisten?.());
</script>

<template>
  <ModalWindow :title="t('settings.title')" large @close="close">
    <div class="flex min-h-0 flex-1">
      <div class="flex w-64 shrink-0 flex-col border-0 border-r border-solid border-surface-5 bg-surface-3 p-4">
        <nav class="min-h-0 flex-1 overflow-y-auto" :aria-label="t('settings.title')">
          <section v-for="group in SETTINGS_GROUPS" :key="group.title" class="mb-4" :aria-labelledby="group.title">
            <h3 :id="group.title" class="m-0 truncate pb-1.5 text-sm font-extrabold uppercase leading-5 text-secondary">{{ t(group.title) }}</h3>
            <button
              v-for="section in group.sections"
              :key="section"
              type="button"
              class="nav-link mb-1 !h-11"
              :class="section === settingsSection ? 'nav-current' : ''"
              :aria-current="section === settingsSection ? 'page' : undefined"
              @click="settingsSection = section"
            >
              <component :is="icons[section]" class="size-icon shrink-0" aria-hidden="true" />
              {{ t(`settings.section.${section}`) }}
            </button>
          </section>
        </nav>
        <p class="m-0 text-sm font-medium leading-5 text-secondary">Fogat {{ version }}<br />{{ system }}</p>
      </div>

      <div class="flex min-w-0 flex-1 flex-col overflow-y-auto bg-surface-2 p-6">
        <p v-if="loading" class="m-0 text-secondary" aria-live="polite">{{ t('common.loading') }}</p>

        <section v-else-if="settingsSection === 'appearance'" class="flex max-w-xl flex-col gap-7">
          <div>
            <label for="field-language" class="field-label">{{ t('settings.language') }}</label>
            <Select id="field-language" v-model="language" :options="LANGUAGES" />
          </div>
          <AppearanceSettings v-model="look" />
        </section>

        <section v-else-if="settingsSection === 'backups'" class="flex max-w-md flex-col gap-5">
          <div>
            <label for="field-interval" class="field-label">{{ t('settings.backupsInterval') }}</label>
            <Select id="field-interval" v-model="interval" :options="intervalOptions" />
            <p class="field-hint">
              {{ interval === '0' ? t('settings.backupsOffText') : interval === '-1' ? t('settings.backupsChangesText') : t('settings.backupsText') }}
            </p>
          </div>
          <div>
            <label for="field-limit" class="field-label">{{ t('settings.backupsLimit') }}</label>
            <Select id="field-limit" v-model="limit" :options="limitOptions" />
            <p class="field-hint">{{ t('settings.backupsLimitHint') }}</p>
          </div>
        </section>

        <section v-else-if="settingsSection === 'servers'">
          <h3 class="panel-title">{{ t('settings.serversDir') }}</h3>
          <p class="m-0 mt-1 text-secondary">{{ t('settings.serversDirHint') }}</p>
          <div class="mt-4 flex flex-wrap items-center gap-3">
            <span class="min-w-0 flex-1 break-all">{{ serversDir }}</span>
            <Button @click="browseServersDir">
              <FolderOpenIcon aria-hidden="true" /> {{ t('settings.change') }}
            </Button>
          </div>
          <div class="mt-7 max-w-md">
            <label for="field-trash" class="field-label">{{ t('settings.trash') }}</label>
            <Select id="field-trash" v-model="trashDays" :options="trashOptions" />
            <p class="field-hint">{{ t('settings.trashHint') }}</p>
          </div>
        </section>

        <section v-else-if="settingsSection === 'java'">
          <p class="m-0 leading-relaxed text-secondary">{{ t('java.text') }}</p>
          <ul class="m-0 mt-2 list-none p-0">
            <li v-for="java in javas" :key="java.major" class="row">
              <div class="min-w-48 flex-1">
                <h3 class="m-0 text-base font-semibold text-contrast">Java {{ java.major }}</h3>
                <p class="m-0 break-all text-sm text-secondary" aria-live="polite">
                  <template v-if="installingJava === java.major">{{ tBackend(javaProgress) || t('java.installing') }}</template>
                  <template v-else-if="!java.resolvedPath">{{ t('java.missing') }}</template>
                  <template v-else>{{ java.managed ? t('java.managed') : java.resolvedPath }}</template>
                </p>
              </div>
              <Button v-if="!java.resolvedPath" :disabled="installingJava !== null" @click="installJavaNow(java.major)">
                <DownloadIcon aria-hidden="true" /> {{ t('java.install') }}
              </Button>
              <Button
                :disabled="installingJava !== null"
                :aria-label="`${t('java.choose')}: Java ${java.major}`"
                @click="browseJava(java.major)"
              >
                {{ t('java.choose') }}
              </Button>
            </li>
          </ul>
        </section>

        <PhoneSettings v-else-if="settingsSection === 'phones'" />

        <AccountSettings v-else-if="settingsSection === 'account'" />

        <section v-else class="flex flex-wrap items-center gap-4">
          <div class="min-w-64 flex-1">
            <h3 class="panel-title">{{ t('settings.logs') }}</h3>
            <p class="m-0 mt-1 text-secondary">{{ t('settings.logsText') }}</p>
          </div>
          <Button @click="run(openLogsFolder)">
            <FolderOpenIcon aria-hidden="true" /> {{ t('settings.logsOpen') }}
          </Button>
        </section>
        <SaveBar :shown="dirty" :saving="saving" @save="save" @reset="reset" />
      </div>
    </div>
  </ModalWindow>
</template>
