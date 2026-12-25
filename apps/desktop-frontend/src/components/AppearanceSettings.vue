<script setup lang="ts">
import { CheckIcon, PencilIcon } from '@orbiont/assets';
import { computed } from 'vue';

import { ACCENT_NAMES, ACCENTS, paletteOf } from '../accents';
import { ORIGINAL_LOOK, type Look } from '../composables/appearance';
import { t } from '../i18n';
import AppIcon from './AppIcon.vue';
import ChoiceCards from './ChoiceCards.vue';
import FogatLogo from './FogatLogo.vue';
import Switch from './Switch.vue';

/** It is seen on the whole app while choosing, before saving. */
const look = defineModel<Look>({ required: true });
function field<K extends keyof Look>(key: K) {
  return computed({
    get: () => look.value[key],
    set: (value: Look[K]) => (look.value = { ...look.value, [key]: value }),
  });
}
const theme = field('theme');
const accent = field('accent');
const density = field('density');
const size = field('interfaceSize');
const motion = field('reduceMotion');

const custom = computed(() => accent.value.startsWith('#'));
const customColor = computed(() => (custom.value ? accent.value : paletteOf(accent.value, false).brand));
const original = computed(() =>
  (Object.keys(ORIGINAL_LOOK) as (keyof Look)[]).every((key) => look.value[key] === ORIGINAL_LOOK[key]),
);

const themes = computed(() => [
  { value: 'system', label: t('look.system') },
  { value: 'dark', label: t('settings.themeDark') },
  { value: 'black', label: t('look.black') },
  { value: 'light', label: t('settings.themeLight') },
]);
</script>

<template>
  <div class="flex flex-col gap-7">
    <ChoiceCards v-model="theme" :label="t('look.theme')" :options="themes">
      <template #default="{ value }">
        <span class="preview" :class="`preview-${value}`" aria-hidden="true"><i /><b /><b /></span>
      </template>
    </ChoiceCards>

    <fieldset class="m-0 min-w-0 border-0 p-0">
      <legend class="p-0 font-semibold text-contrast">{{ t('look.accent') }}</legend>
      <p class="m-0 mt-0.5 text-sm text-secondary">{{ t('look.accentText') }}</p>
      <div class="mt-3 grid grid-cols-7 gap-x-1 gap-y-3">
        <label v-for="name in ACCENT_NAMES" :key="name" class="swatch">
          <input v-model="accent" type="radio" name="accent" :value="name" class="sr-only" />
          <span class="dot" :style="{ background: ACCENTS[name].brand }" aria-hidden="true">
            <CheckIcon v-if="accent === name" class="size-icon-sm text-[#15171b]" />
          </span>
          {{ t(`look.color.${name}`) }}
        </label>
        <label class="swatch">
          <input
            type="color"
            class="color-input"
            :value="customColor"
            :aria-label="t('look.customPick')"
            @input="accent = ($event.target as HTMLInputElement).value"
          />
          <span class="dot" :class="custom ? '' : 'dot-any'" :style="custom ? { background: accent } : {}" aria-hidden="true">
            <CheckIcon v-if="custom" class="size-icon-sm" :style="{ color: paletteOf(accent, false).text }" />
            <PencilIcon v-else class="size-icon-sm text-[#15171b]" />
          </span>
          {{ t('look.custom') }}
        </label>
      </div>
      <div class="mt-4 flex items-center gap-5 rounded-2xl border border-solid border-surface-5 bg-surface-3 p-4">
        <AppIcon />
        <FogatLogo :scale="2" />
        <p class="m-0 min-w-0 flex-1 text-sm text-secondary">{{ t('look.iconHint') }}</p>
      </div>
    </fieldset>

    <ChoiceCards
      v-model="density"
      :label="t('look.density')"
      :hint="t('look.densityText')"
      :options="[
        { value: 'comfortable', label: t('look.comfortable') },
        { value: 'compact', label: t('look.compact') },
      ]"
    />
    <ChoiceCards
      v-model="size"
      :label="t('look.size')"
      :hint="t('look.sizeText')"
      :options="[
        { value: 'small', label: t('look.small') },
        { value: 'normal', label: t('look.normal') },
        { value: 'large', label: t('look.large') },
      ]"
    />
    <Switch v-model="motion" :label="t('look.motion')" :hint="t('look.motionText')" />
    <button type="button" class="link-button mb-3 self-start"
      :class="original ? '!cursor-default opacity-40' : ''"
      :aria-disabled="original"
      @click="look = { ...ORIGINAL_LOOK }">
      {{ t('look.reset') }}
    </button>
  </div>
</template>

<style scoped>
.swatch {
  position: relative;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 0.375rem;
  color: var(--color-text-default);
  font-size: 0.8125rem;
  cursor: pointer;
}
.dot {
  display: flex;
  width: 2.25rem;
  height: 2.25rem;
  align-items: center;
  justify-content: center;
  border-radius: 999px;
  transition: transform 0.12s ease-out;
}
.dot-any {
  background: conic-gradient(#f87171, #fcd34d, #86efac, #7dd3fc, #a5b4fc, #f9a8d4, #f87171);
}
.swatch:hover .dot {
  transform: scale(1.08);
}
.swatch:has(:checked) .dot,
.dot:not(.dot-any):has(svg) {
  box-shadow:
    0 0 0 3px var(--surface-1),
    0 0 0 5px var(--color-brand);
}
.swatch:has(:focus-visible) .dot {
  outline: 1px solid var(--color-brand);
  outline-offset: 1px;
}
/* The chosen one already has its own circle: the line goes outside it. */
.swatch:has(:checked:focus-visible) .dot {
  outline-offset: 6px;
}
.color-input {
  position: absolute;
  top: 0;
  width: 2.25rem;
  height: 2.25rem;
  margin: 0;
  border: 0;
  padding: 0;
  opacity: 0;
  cursor: pointer;
}
/* A tiny window: its menu, and two lines of content. */
.preview {
  display: grid;
  grid-template: 1fr 1fr / 32% 1fr;
  gap: 0.375rem;
  height: 3.5rem;
  margin-bottom: 0.625rem;
  overflow: hidden;
  border: 1px solid var(--surface-5);
  border-radius: 0.5rem;
  background: var(--page);
  --page: #16181c;
  --side: #27292e;
  --line: #42444a;
}
.preview i {
  grid-row: 1 / 3;
  background: var(--side);
}
.preview b {
  align-self: end;
  width: 75%;
  height: 0.375rem;
  border-radius: 999px;
  background: var(--color-brand);
}
.preview b:last-child {
  align-self: start;
  width: 55%;
  background: var(--line);
}
.preview-black {
  --page: #000000;
  --side: #1b1b20;
  --line: #42444a;
}
.preview-light {
  --page: #ebebeb;
  --side: #ffffff;
  --line: #cccccc;
}
.preview-system {
  background: linear-gradient(115deg, #16181c 55%, #ebebeb 55%);
}
</style>
