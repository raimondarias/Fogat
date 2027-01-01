<script setup lang="ts">
import { ChevronRightIcon } from '@orbiont/assets';

import { t, type TextKey } from '../i18n';
import type { Edition } from '../editions';
import PixelBanner from './PixelBanner.vue';

/** The first choice of a new server: who can join it, or what it comes from. */
const emit = defineEmits<{ choose: [edition: Edition] }>();

const main: { edition: Edition; title: string; text: TextKey; scene: string }[] = [
  { edition: 'java', title: 'Java', text: 'create.javaText', scene: 'Vanilla' },
  { edition: 'bedrock', title: 'Bedrock', text: 'create.bedrockText', scene: 'Bedrock' },
  { edition: 'crossplay', title: 'Crossplay', text: 'create.crossplayText', scene: 'crossplay' },
];
const rest: { edition: Edition; title: TextKey; text: TextKey; scene: string }[] = [
  { edition: 'modpack', title: 'create.packsTitle', text: 'create.modpackText', scene: 'modpack' },
  { edition: 'custom', title: 'create.customTitle', text: 'create.customText', scene: 'custom' },
];
</script>

<template>
  <div class="stagger mt-5 grid grid-cols-3 gap-4">
    <button v-for="one in main" :key="one.edition" type="button" class="banner-card edition" @click="emit('choose', one.edition)">
      <span class="banner h-36 w-full"><PixelBanner :scene="one.scene" animated class="absolute inset-0" /></span>
      <span class="block p-4">
        <span class="block text-lg font-bold text-contrast">{{ one.title }}</span>
        <span class="mt-0.5 block text-sm leading-snug text-secondary">{{ t(one.text) }}</span>
      </span>
    </button>
    <button
      v-for="one in rest"
      :key="one.edition"
      type="button"
      class="banner-card edition col-span-3 !flex-row items-center"
      @click="emit('choose', one.edition)"
    >
      <span class="banner h-20 w-56 shrink-0"><PixelBanner :scene="one.scene" animated class="absolute inset-0" /></span>
      <span class="block min-w-0 flex-1 px-4">
        <span class="block text-lg font-bold text-contrast">{{ t(one.title) }}</span>
        <span class="mt-0.5 block text-sm leading-snug text-secondary">{{ t(one.text) }}</span>
      </span>
      <ChevronRightIcon class="flip me-4 size-icon shrink-0 text-secondary" aria-hidden="true" />
    </button>
  </div>
</template>

<style scoped>
.edition {
  padding: 0;
  color: var(--color-text-default);
  font: inherit;
  text-align: start;
  cursor: pointer;
}
</style>
