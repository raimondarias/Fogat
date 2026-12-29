<script setup lang="ts">
import { ImageIcon, XIcon } from '@orbiont/assets';
import { computed, ref, useId } from 'vue';

import { toast } from '../composables/feedback';
import { t } from '../i18n';
import { SCENES } from '../../../join/invite.js';

/** Nothing, a landscape or a picture of one's own. */
const props = defineProps<{
  label: string;
  pictures: Record<string, string>;
  scenes?: boolean;
  upload: (file: File) => Promise<string>;
}>();
const model = defineModel<string>({ required: true });
const name = useId();
const working = ref(false);
/** Still there after choosing another one, until the window closes. */
const mine = ref(SCENES.includes(model.value) ? '' : model.value);
const own = computed(() => {
  const candidate = model.value && !SCENES.includes(model.value) ? model.value : mine.value;
  return candidate && candidate in props.pictures ? candidate : '';
});

async function pick(event: Event) {
  const input = event.target as HTMLInputElement;
  const file = input.files?.[0];
  input.value = '';
  if (!file) return;
  working.value = true;
  try {
    model.value = mine.value = await props.upload(file);
  } catch {
    toast('error', t('design.picture.failed'));
  }
  working.value = false;
}
</script>

<template>
  <fieldset class="m-0 min-w-0 border-0 p-0">
    <legend class="field-label p-0">{{ label }}</legend>
    <div class="grid grid-cols-4 gap-2">
      <label class="option" :title="t('design.picture.none')">
        <input v-model="model" type="radio" :name="name" value="" class="sr-only" :aria-label="t('design.picture.none')" />
        <XIcon class="size-icon-sm text-secondary" aria-hidden="true" />
      </label>
      <template v-if="scenes">
        <label v-for="(scene, i) in SCENES" :key="scene" class="option" :title="t('design.picture.scene', { number: i + 1 })">
          <input v-model="model" type="radio" :name="name" :value="scene" class="sr-only" :aria-label="t('design.picture.scene', { number: i + 1 })" />
          <img :src="pictures[scene]" alt="" class="pixels" />
        </label>
      </template>
      <label v-if="own" class="option" :title="t('design.picture.own')">
        <input v-model="model" type="radio" :name="name" :value="own" class="sr-only" :aria-label="t('design.picture.own')" />
        <img v-if="pictures[own]" :src="pictures[own]" alt="" />
      </label>
    </div>
    <label class="upload mt-2" :class="working ? 'opacity-50' : ''">
      <input type="file" accept="image/png,image/jpeg,image/webp,image/gif" class="sr-only" :disabled="working" @change="pick" />
      <ImageIcon class="size-icon-sm" aria-hidden="true" /> {{ t('design.picture.upload') }}
    </label>
  </fieldset>
</template>

<style scoped>
.option {
  display: flex;
  height: 2.75rem;
  align-items: center;
  justify-content: center;
  overflow: hidden;
  border: 1px solid var(--surface-5);
  border-radius: 0.625rem;
  background: var(--surface-3);
  cursor: pointer;
}
.option img {
  width: 100%;
  height: 100%;
  object-fit: cover;
}
.option .pixels {
  image-rendering: pixelated;
}
.option:hover {
  border-color: var(--color-text-tertiary);
}
.option:has(:checked) {
  border-color: var(--color-brand);
  box-shadow: 0 0 0 1px var(--color-brand);
}
.option:has(:focus-visible),
.upload:has(:focus-visible) {
  outline: 2px solid var(--color-brand);
  outline-offset: 2px;
}
.upload {
  display: inline-flex;
  align-items: center;
  gap: 0.375rem;
  border-radius: 0.625rem;
  background: var(--surface-4);
  box-shadow: inset 0 0 0 1px var(--surface-5);
  padding: 0.375rem 0.625rem;
  color: var(--color-text-primary);
  font-size: 0.875rem;
  font-weight: 600;
  cursor: pointer;
  transition: filter 0.15s ease;
}
.upload:hover {
  filter: brightness(1.1);
}
</style>
