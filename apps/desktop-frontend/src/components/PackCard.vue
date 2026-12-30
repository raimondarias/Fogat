<script setup lang="ts">
import { PlusIcon, XIcon } from '@orbiont/assets';
import { useRouter } from 'vue-router';

import { discardPack, type PackDownload } from '../composables/modpacks';
import { useProgress } from '../composables/tasks';
import { t } from '../i18n';
import PixelBanner from './PixelBanner.vue';
import ProgressBar from './ProgressBar.vue';
import ProjectIcon from './ProjectIcon.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

/** A modpack among the servers: it will be one of them when it is ready. */
const props = defineProps<{ pack: PackDownload }>();
const router = useRouter();
const { percent } = useProgress(() => props.pack.id);
</script>

<template>
  <li class="banner-card">
    <div class="banner h-24"><PixelBanner scene="modpack" animated /></div>
    <div class="flex flex-1 flex-col p-4 pt-0">
      <span class="icon"><ProjectIcon :url="pack.icon" class="size-10" /></span>
      <h2 class="m-0 mt-2 truncate text-lg font-bold text-contrast" dir="auto" :title="pack.title">{{ pack.title }}</h2>
      <p class="m-0 text-sm text-secondary">
        {{ pack.file ? `${pack.file.info.kind} ${pack.file.info.version} · ${t('modpack.ready')}` : t('content.modpack') }}
      </p>
      <div class="mt-3 flex min-h-9 items-center gap-3">
        <template v-if="pack.file">
          <Button class="ms-auto" :aria-label="`${t('modpack.discard')}: ${pack.title}`" @click="discardPack(pack.id)">{{ t('modpack.discard') }}</Button>
          <Button type="colored" :aria-label="`${t('servers.create')}: ${pack.title}`" @click="router.push(`/create?pack=${pack.id}`)">
            <PlusIcon aria-hidden="true" /> {{ t('servers.create') }}
          </Button>
        </template>
        <template v-else>
          <div class="min-w-0 flex-1">
            <p class="m-0 mb-1.5 flex gap-2 text-sm text-secondary">
              <span class="min-w-0 flex-1 truncate">{{ t('modpack.downloading') }}</span>
              <span v-if="percent !== null" class="font-semibold tabular-nums text-primary">{{ percent }}%</span>
            </p>
            <ProgressBar :percent="percent" :label="`${t('modpack.downloading')}: ${pack.title}`" />
          </div>
          <Button :aria-label="`${t('modpack.cancel')}: ${pack.title}`" @click="discardPack(pack.id)">
            <XIcon aria-hidden="true" /> {{ t('common.cancel') }}
          </Button>
        </template>
      </div>
    </div>
  </li>
</template>

<style scoped>
.icon {
  position: relative;
  display: inline-flex;
  align-self: flex-start;
  margin-top: -1.75rem;
  border-radius: 0.875rem;
  background: var(--surface-2);
  padding: 0.375rem;
}
</style>
