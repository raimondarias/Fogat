<script setup lang="ts">
import { CalendarClock, ChevronRight, Folder, Globe, History, Link, LoaderCircle, Puzzle, Rocket, ScrollText, SlidersHorizontal, UserCheck } from 'lucide-vue-next';
import { computed, ref, watch, type Component } from 'vue';

import OwnServer from '../components/OwnServer.vue';
import { inside } from '../here';
import { locale, loadSettingTexts, problem, t } from '../i18n';
import { link, type Server } from '../link';
import { openPage, route, type Page } from '../route';
import AccessPage from './manage/AccessPage.vue';
import AddressPage from './manage/AddressPage.vue';
import ContentPage from './manage/ContentPage.vue';
import FilesPage from './manage/FilesPage.vue';
import GamerulesPage from './manage/GamerulesPage.vue';
import PropertiesPage from './manage/PropertiesPage.vue';
import StartupPage from './manage/StartupPage.vue';
import TasksPage from './manage/TasksPage.vue';
import { pagesOf, pageTitle } from './manage/titles';
import VersionPage from './manage/VersionPage.vue';
import WorldsPage from './manage/WorldsPage.vue';

const props = defineProps<{ server: Server }>();
const pages: Record<Page, { icon: Component; view: Component }> = {
  properties: { icon: SlidersHorizontal, view: PropertiesPage },
  gamerules: { icon: ScrollText, view: GamerulesPage },
  startup: { icon: Rocket, view: StartupPage },
  tasks: { icon: CalendarClock, view: TasksPage },
  content: { icon: Puzzle, view: ContentPage },
  worlds: { icon: Globe, view: WorldsPage },
  files: { icon: Folder, view: FilesPage },
  address: { icon: Link, view: AddressPage },
  access: { icon: UserCheck, view: AccessPage },
  version: { icon: History, view: VersionPage },
};
const names = computed(() => pagesOf(props.server));
/** That Fogat is from before these pages. */
const old = computed(() => link.phase === 'online' && link.features < 1);

const ready = ref(false);
const failed = ref('');
async function prepare() {
  failed.value = '';
  try {
    await loadSettingTexts();
    ready.value = true;
  } catch (error) {
    failed.value = problem(error);
  }
}
watch(locale, prepare, { immediate: true });
</script>

<template>
  <div class="page stack arrive">
    <p v-if="old" class="card">{{ t('manage.oldPc') }}</p>
    <div v-else-if="failed" class="card stack">
      <p>{{ failed }}</p>
      <button type="button" class="button" @click="prepare">{{ t('common.retry') }}</button>
    </div>
    <p v-else-if="!ready" class="wait" role="status"><LoaderCircle class="spin soft" :size="24" aria-hidden="true" /><span class="sr">{{ t('common.loading') }}</span></p>
    <component :is="pages[route.page].view" v-else-if="route.page && names.includes(route.page)" :server="server" />
    <template v-else>
      <ul class="list">
        <li v-for="name in names" :key="name">
          <button type="button" class="item row" @click="openPage(name)">
            <span class="what" aria-hidden="true"><component :is="pages[name].icon" :size="20" /></span>
            <span class="grow">
              <span class="name">{{ pageTitle(name, server) }}</span>
              <span class="soft small about">{{ t(`manage.${name}`) }}</span>
            </span>
            <ChevronRight :size="18" class="soft flip" aria-hidden="true" />
          </button>
        </li>
      </ul>
      <OwnServer v-if="inside" :server="server" />
    </template>
  </div>
</template>

<style scoped>
.what {
  display: grid;
  place-items: center;
  width: 2.75rem;
  height: 2.75rem;
  border-radius: 0.875rem;
  background: var(--raised);
  color: var(--brand);
  transition: transform 0.35s var(--spring);
}
.item {
  min-height: 4.5rem;
}
.item:active .what {
  transform: scale(0.88);
}
.name {
  display: block;
  color: var(--strong);
  font-weight: 500;
}
.about {
  display: block;
}
.wait {
  display: grid;
  place-items: center;
  height: 10rem;
}
</style>
