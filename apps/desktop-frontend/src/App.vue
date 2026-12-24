<script setup lang="ts">
import { PlusIcon, ServerStackIcon, SettingsIcon } from '@orbiont/assets';
import { onMounted, ref } from 'vue';
import { RouterLink, RouterView } from 'vue-router';

import { applySettings } from './applySettings';
import { getSettings, errorMessage } from './api';
import logoDarkUrl from './assets/fogat-logo-fondo-oscuro.svg?url';
import logoLightUrl from './assets/fogat-logo-fondo-claro.svg?url';
import { t } from './i18n';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

const loadingSettings = ref(true);
const settingsError = ref('');

async function loadSettings() {
  loadingSettings.value = true;
  settingsError.value = '';
  try {
    applySettings(await getSettings());
  } catch (error) {
    settingsError.value = t('app.settingsError', { error: errorMessage(error) });
  } finally {
    loadingSettings.value = false;
  }
}

onMounted(loadSettings);
</script>

<template>
  <div class="flex min-h-screen bg-surface-1 text-primary">
    <aside class="flex w-64 shrink-0 flex-col gap-6 border-r border-surface-5 bg-surface-2 p-5">
      <div class="px-1 pb-1">
        <img
          :src="logoDarkUrl"
          alt="Fogat"
          width="140"
          height="60"
          class="logo-full logo-dark"
        />
        <img
          :src="logoLightUrl"
          alt="Fogat"
          width="140"
          height="60"
          class="logo-full logo-light"
        />
      </div>

      <nav class="flex flex-col gap-1.5" aria-label="Fogat">
        <RouterLink to="/" class="nav-link">
          <ServerStackIcon class="size-6 shrink-0" aria-hidden="true" />
          <span>{{ t('nav.servers') }}</span>
        </RouterLink>
        <RouterLink to="/create" class="nav-link">
          <PlusIcon class="size-6 shrink-0" aria-hidden="true" />
          <span>{{ t('nav.create') }}</span>
        </RouterLink>
        <RouterLink to="/settings" class="nav-link">
          <SettingsIcon class="size-6 shrink-0" aria-hidden="true" />
          <span>{{ t('nav.settings') }}</span>
        </RouterLink>
      </nav>
    </aside>

    <main class="thin-scroll min-w-0 flex-1 overflow-y-auto p-8">
      <p v-if="loadingSettings" class="text-secondary" aria-live="polite">
        {{ t('common.loading') }}
      </p>
      <div
        v-else-if="settingsError"
        role="alert"
        class="mb-6 flex flex-wrap items-center gap-3 rounded-xl border border-red bg-highlight-red px-4 py-3"
      >
        <span class="min-w-0 flex-1">{{ settingsError }}</span>
        <Button @click="loadSettings">{{ t('common.retry') }}</Button>
      </div>
      <RouterView />
    </main>
  </div>
</template>

<style scoped>
/* Full wordmark logo (35x15 artwork shown at exact 4x = 140x60, pixelated). */
.logo-full {
  display: block;
  image-rendering: pixelated;
}
html[data-theme='dark'] .logo-light {
  display: none;
}
html[data-theme='light'] .logo-dark {
  display: none;
}
.nav-link svg {
  stroke-width: 2;
}
.nav-link {
  display: flex;
  align-items: center;
  gap: 0.625rem;
  border-radius: 0.75rem;
  padding: 0.5625rem 0.75rem;
  color: var(--color-text-tertiary);
  text-decoration: none;
  font-weight: 600;
}
.nav-link:hover {
  background: var(--surface-3);
  color: var(--color-text-primary);
}
.nav-link.router-link-active {
  background: var(--surface-4);
  color: var(--color-text-primary);
}
</style>
