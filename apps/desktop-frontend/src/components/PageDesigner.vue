<script setup lang="ts">
import { ListOrderedIcon, MonitorIcon, PaletteIcon } from '@orbiont/assets';
import { computed, onMounted, ref, type Component } from 'vue';

import * as api from '../api';
import PhoneIcon from '../assets/phone.svg';
import { confirm, guardUnsaved } from '../composables/feedback';
import { usePagePictures } from '../composables/pagePictures';
import { run } from '../composables/servers';
import { t } from '../i18n';
import { finished, preparePicture, TEMPLATES, usualDesign, type PageDesign } from '../pageDesign';
import ChoiceCards from './ChoiceCards.vue';
import InvitePreview from './InvitePreview.vue';
import ModalWindow from './ModalWindow.vue';
import PageBlocks from './PageBlocks.vue';
import PicturePicker from './PicturePicker.vue';
import SaveBar from './SaveBar.vue';
import TabBar from './TabBar.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

/** Designs the invitation page of a server, next to how it will look. */
const props = defineProps<{ serverId: number }>();
const emit = defineEmits<{ close: [] }>();

const copy = (design: PageDesign) => JSON.parse(JSON.stringify(design)) as PageDesign;
const design = ref<PageDesign>(usualDesign());
const saved = ref('');
/** Whether the page has a design of its own now. */
const own = ref(false);
const invitation = ref<api.PageInvitation | null>(null);
const saving = ref(false);
const section = ref<'look' | 'content'>('look');
const device = ref<'desktop' | 'phone'>('desktop');

const dirty = computed(() => Boolean(saved.value) && JSON.stringify(design.value) !== saved.value);
const { canLeave } = guardUnsaved(() => dirty.value);
const pictures = usePagePictures(props.serverId, () => [
  design.value.logo,
  design.value.banner,
  design.value.backdrop,
  ...design.value.blocks.flatMap((block) => (block.kind === 'gallery' ? block.images : [])),
]);
const upload = async (file: File, longest = 1920) => {
  const name = await api.addPageImage(props.serverId, await preparePicture(file, longest));
  pictures[name] ||= await api.pageImage(props.serverId, name);
  return name;
};

function show(found: PageDesign | null) {
  own.value = found !== null;
  design.value = found ? copy(found) : usualDesign();
  saved.value = JSON.stringify(design.value);
}
onMounted(async () => {
  const fine = await run(async () => {
    const page = await api.getPage(props.serverId);
    invitation.value = page.invitation;
    show(page.design);
  });
  if (!fine) emit('close');
});

async function save() {
  saving.value = true;
  await run(async () => show(await api.savePage(props.serverId, finished(design.value))), t('design.saved'));
  saving.value = false;
}
const reset = () => (design.value = JSON.parse(saved.value) as PageDesign);
async function restore() {
  const { confirmed } = await confirm({
    title: t('design.restore'),
    text: t('design.restoreText'),
    confirmLabel: t('design.restore'),
    danger: true,
  });
  if (confirmed) await run(async () => show(await api.savePage(props.serverId, null)), t('design.saved'));
}
async function close() {
  if (await canLeave()) emit('close');
}

const isTemplate = (look: object) => Object.entries(look).every(([key, value]) => design.value[key as keyof PageDesign] === value);
const colors = [
  { key: 'background', label: 'design.background' },
  { key: 'card', label: 'design.card' },
  { key: 'accent', label: 'design.accent' },
] as const;
const centered = computed({
  get: () => (design.value.centered ? 'center' : 'start'),
  set: (value) => (design.value.centered = value === 'center'),
});
const fonts = {
  system: 'inherit',
  rounded: "ui-rounded, 'SF Pro Rounded', Quicksand, 'Arial Rounded MT Bold', sans-serif",
  serif: 'ui-serif, Georgia, serif',
  mono: 'ui-monospace, Menlo, Consolas, monospace',
};
// Drawings are components here, whatever their type says.
const phone = PhoneIcon as unknown as Component;
const radius = { square: '0', soft: '0.5rem', round: '1rem' };
</script>

<template>
  <ModalWindow :title="t('design.title')" full @close="close">
    <div class="flex min-h-0 flex-1 max-md:flex-col">
      <div class="relative flex w-[25rem] shrink-0 max-md:h-3/5 max-md:w-full flex-col border-0 border-e border-solid border-surface-5">
        <TabBar
          v-model="section"
          class="mx-5 mb-2 mt-4"
          :label="t('design.title')"
          :tabs="[
            { value: 'look', label: t('design.appearance'), icon: PaletteIcon },
            { value: 'content', label: t('design.content'), icon: ListOrderedIcon },
          ]"
        />
        <div v-if="invitation" :key="section" class="min-h-0 flex-1 overflow-y-auto p-5 pb-36 pt-3" role="tabpanel">
          <div v-if="section === 'look'" class="flex flex-col gap-7">
            <fieldset class="m-0 min-w-0 border-0 p-0">
              <legend class="field-label !mb-0 p-0">{{ t('design.templates') }}</legend>
              <p class="m-0 text-sm text-secondary">{{ t('design.templatesText') }}</p>
              <div class="mt-3 grid grid-cols-3 gap-2">
                <button
                  v-for="{ label, look } in TEMPLATES"
                  :key="label"
                  type="button"
                  class="template"
                  :aria-pressed="isTemplate(look)"
                  @click="Object.assign(design, look)"
                >
                  <span class="sample" :style="{ background: look.background }" aria-hidden="true">
                    <img v-if="look.banner || look.backdrop" :src="pictures[look.banner || look.backdrop]" alt="" />
                    <span :style="{ background: look.card, borderRadius: radius[look.corners] }"><i :style="{ background: look.accent }" /></span>
                  </span>
                  {{ t(label) }}
                </button>
              </div>
            </fieldset>

            <fieldset class="m-0 min-w-0 border-0 p-0">
              <legend class="field-label !mb-0 p-0">{{ t('design.colors') }}</legend>
              <p class="m-0 text-sm text-secondary">{{ t('design.colorsText') }}</p>
              <div class="mt-3 grid grid-cols-3 gap-2">
                <label v-for="{ key, label } in colors" :key="key" class="color">
                  <input v-model="design[key]" type="color" />
                  {{ t(label) }}
                </label>
              </div>
            </fieldset>

            <ChoiceCards
              v-model="design.font"
              :label="t('design.font')"
              :columns="2"
              :options="[
                { value: 'system', label: t('design.font.system') },
                { value: 'rounded', label: t('design.font.rounded') },
                { value: 'serif', label: t('design.font.serif') },
                { value: 'mono', label: t('design.font.mono') },
              ]"
            >
              <template #default="{ value }">
                <span class="mb-1 block text-2xl text-contrast" :style="{ fontFamily: fonts[value] }" aria-hidden="true">Aa</span>
              </template>
            </ChoiceCards>

            <ChoiceCards
              v-model="design.corners"
              :label="t('design.corners')"
              :columns="2"
              :options="[
                { value: 'square', label: t('design.corners.square') },
                { value: 'soft', label: t('design.corners.soft') },
                { value: 'round', label: t('design.corners.round') },
              ]"
            />
            <ChoiceCards
              v-model="centered"
              :label="t('design.align')"
              :options="[
                { value: 'start', label: t('design.align.start') },
                { value: 'center', label: t('design.align.center') },
              ]"
            />
            <PicturePicker v-model="design.logo" :label="t('design.logo')" :pictures="pictures" :upload="(file) => upload(file, 512)" />
            <PicturePicker v-model="design.banner" :label="t('design.banner')" :pictures="pictures" :upload="upload" scenes />
            <PicturePicker v-model="design.backdrop" :label="t('design.backdrop')" :pictures="pictures" :upload="upload" scenes />
            <button v-if="own" type="button" class="link-button self-start" @click="restore">{{ t('design.restore') }}</button>
          </div>

          <div v-else class="flex flex-col gap-5">
            <div>
              <label for="design-title" class="field-label">{{ t('design.heading') }}</label>
              <Input id="design-title" v-model="design.title" wrapper-class="w-full" :maxlength="80" :placeholder="invitation.name" autocomplete="off" />
            </div>
            <div>
              <label for="design-intro" class="field-label">{{ t('design.intro') }}</label>
              <textarea id="design-intro" v-model="design.intro" class="area" rows="3" maxlength="300" dir="auto" />
            </div>
            <PageBlocks v-model="design.blocks" :pictures="pictures" :upload="upload" />
            <p class="m-0 text-sm text-secondary">{{ t('design.mark') }}</p>
          </div>
        </div>
        <SaveBar class="mx-4" narrow :shown="dirty" :saving="saving" @save="save" @reset="reset" />
      </div>

      <section class="flex min-w-0 flex-1 flex-col bg-surface-2" :aria-label="t('design.preview')">
        <div class="flex items-center gap-3 px-5 py-4">
          <h3 class="m-0 flex-1 text-base font-bold text-contrast">{{ t('design.preview') }}</h3>
          <TabBar
            v-model="device"
            compact
            :label="t('design.preview')"
            :tabs="[
              { value: 'desktop', label: t('design.desktop'), icon: MonitorIcon },
              { value: 'phone', label: t('design.phone'), icon: phone },
            ]"
          />
        </div>
        <div class="flex min-h-0 flex-1 justify-center px-5 pb-5">
          <div
            class="h-full overflow-y-auto border border-solid border-surface-5"
            :class="device === 'phone' ? 'w-[24.5rem] rounded-3xl' : 'w-full rounded-xl'"
            tabindex="0"
          >
            <InvitePreview v-if="invitation" :invitation="invitation" :design="design" :pictures="pictures" :label="t('design.preview')" class="min-h-full" />
          </div>
        </div>
      </section>
    </div>
  </ModalWindow>
</template>

<style scoped>
/* Safari does not stretch what a button has inside unless it is told. */
.template {
  display: flex;
  flex-direction: column;
  align-items: stretch;
  text-align: center;
  gap: 0.375rem;
  border: 0;
  border-radius: 0.75rem;
  background: transparent;
  padding: 0;
  color: var(--color-text-default);
  font: inherit;
  font-size: 0.8125rem;
  cursor: pointer;
}
.sample {
  position: relative;
  display: block;
  width: 100%;
  height: 4rem;
  overflow: hidden;
  border: 1px solid var(--surface-5);
  border-radius: 0.75rem;
}
.sample img {
  position: absolute;
  top: 0;
  width: 100%;
  height: 45%;
  object-fit: cover;
  object-position: center 72%;
  image-rendering: pixelated;
}
.sample > span {
  position: absolute;
  inset: 32% 14% 16%;
  display: flex;
  align-items: flex-end;
  padding: 0.375rem;
}
.sample i {
  width: 45%;
  height: 0.4rem;
}
.template:hover .sample {
  border-color: var(--color-text-tertiary);
}
.template[aria-pressed='true'] .sample {
  border-color: var(--color-brand);
  box-shadow: 0 0 0 1px var(--color-brand);
}
.color {
  display: flex;
  flex-direction: column;
  gap: 0.375rem;
  color: var(--color-text-default);
  font-size: 0.8125rem;
  cursor: pointer;
}
.color input {
  width: 100%;
  height: 2.5rem;
  border: 1px solid var(--surface-5);
  border-radius: 0.625rem;
  background: var(--surface-3);
  padding: 0.25rem;
  cursor: pointer;
}
.color input::-webkit-color-swatch-wrapper {
  padding: 0;
}
.color input::-webkit-color-swatch {
  border: 0;
  border-radius: 0.375rem;
}
</style>
