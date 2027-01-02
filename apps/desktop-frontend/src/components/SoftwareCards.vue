<script setup lang="ts">
import { computed } from 'vue';

import { isExperimental, isMojangs } from '../composables/serverTabs';
import { t, tBackend, type TextKey } from '../i18n';
import { softwareIcon } from '../softwareIcons';
import PixelBanner from './PixelBanner.vue';

/** The kinds of server, one card each. */
const props = defineProps<{
  /** Why the official Bedrock server cannot run on this PC. */
  bedrockProblem: string | null;
  /** The one a server already has. */
  current?: string;
  /** The one picked so far; `null` for none yet. */
  selected?: string | null;
  /** Just these; all if it is not said. */
  only?: string[];
}>();
const emit = defineEmits<{ choose: [kind: string] }>();

const all: { title: TextKey; kinds: { name: string; text: TextKey }[] }[] = [
  {
    title: 'create.groupPlugins',
    kinds: [
      { name: 'Paper', text: 'kind.paper' },
      { name: 'Leaf', text: 'kind.leaf' },
      { name: 'Purpur', text: 'kind.purpur' },
      { name: 'Spigot', text: 'kind.spigot' },
      { name: 'Folia', text: 'kind.folia' },
      { name: 'Arclight', text: 'kind.arclight' },
      { name: 'Sponge', text: 'kind.sponge' },
      { name: 'Soulshale', text: 'kind.soulshale' },
    ],
  },
  {
    title: 'create.groupMods',
    kinds: [
      { name: 'Fabric', text: 'kind.fabric' },
      { name: 'NeoForge', text: 'kind.neoforge' },
      { name: 'Forge', text: 'kind.forge' },
      { name: 'Quilt', text: 'kind.quilt' },
    ],
  },
  {
    title: 'create.groupVanilla',
    kinds: [
      { name: 'Vanilla', text: 'kind.vanilla' },
      { name: 'Horizon', text: 'kind.horizon' },
    ],
  },
  {
    title: 'create.groupBedrock',
    kinds: [
      { name: 'Bedrock', text: 'kind.bedrock' },
      { name: 'Endstone', text: 'kind.endstone' },
      { name: 'Altay', text: 'kind.altay' },
      { name: 'Chorus', text: 'kind.chorus' },
    ],
  },
];
const groups = computed(() =>
  all
    .map((group) => ({ ...group, kinds: group.kinds.filter((one) => props.only?.includes(one.name) ?? true) }))
    .filter((group) => group.kinds.length),
);
</script>

<template>
  <section v-for="group in groups" :key="group.title" class="mt-7">
    <h2 class="m-0 text-base font-bold text-contrast">{{ t(group.title) }}</h2>
    <div class="stagger mt-3 grid grid-cols-2 gap-4">
      <button
        v-for="option in group.kinds"
        :key="option.name"
        type="button"
        class="banner-card kind-card"
        :class="selected === option.name ? 'is-selected' : ''"
        :aria-pressed="selected === undefined ? undefined : selected === option.name"
        :disabled="isMojangs(option.name) && bedrockProblem !== null"
        @click="emit('choose', option.name)"
      >
        <span class="banner h-20 w-full"><PixelBanner :scene="option.name" animated class="absolute inset-0" /></span>
        <span class="kind-icon">
          <img :src="softwareIcon(option.name)" alt="" class="size-10 object-contain" />
        </span>
        <span class="block px-4 pb-4 pt-1.5">
          <span class="flex items-center gap-2 font-bold text-contrast">
            {{ option.name }}
            <span v-if="option.name === current" class="rounded-md bg-brand-highlight px-1.5 py-0.5 text-xs font-semibold">
              {{ t('software.current') }}
            </span>
            <span v-else-if="option.name === 'Paper'" class="rounded-md bg-surface-5 px-1.5 py-0.5 text-xs font-semibold">
              {{ t('create.recommended') }}
            </span>
            <span v-else-if="isExperimental(option.name)" class="rounded-md bg-highlight-orange px-1.5 py-0.5 text-xs font-semibold text-orange">
              {{ t('create.experimental') }}
            </span>
          </span>
          <span class="mt-0.5 block text-sm leading-snug text-secondary">{{ t(option.text) }}</span>
          <span v-if="isMojangs(option.name) && bedrockProblem" class="mt-2 block text-sm leading-snug text-orange">
            {{ tBackend(bedrockProblem) }}
          </span>
        </span>
      </button>
    </div>
  </section>
</template>

<style scoped>
.kind-card {
  padding: 0;
  color: var(--color-text-default);
  font: inherit;
  text-align: start;
  cursor: pointer;
}
.kind-card:disabled {
  cursor: default;
}
.kind-card:disabled .banner,
.kind-card:disabled .kind-icon img {
  opacity: 0.45;
}
.kind-card > * {
  display: block;
}
.kind-card.is-selected {
  border-color: var(--color-brand);
  box-shadow: 0 0 0 1px var(--color-brand);
}
.kind-icon {
  position: relative;
  margin: -1.5rem 0 0 1rem;
  width: max-content;
  border-radius: 0.875rem;
  background: var(--surface-2);
  padding: 0.375rem;
}
</style>
