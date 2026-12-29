<script setup lang="ts">
import {
  ChevronDownIcon,
  ChevronUpIcon,
  ImagesIcon,
  LinkIcon,
  ListOrderedIcon,
  LogInIcon,
  MessageIcon,
  PlusIcon,
  TrashIcon,
  TypeIcon,
  UsersIcon,
  WorldIcon,
  XIcon,
} from '@orbiont/assets';
import { computed, nextTick, ref, useId, type Component } from 'vue';

import { toast } from '../composables/feedback';
import { t } from '../i18n';
import { isSecure, MOST_BLOCKS, MOST_ITEMS, NEW_BLOCKS, SINGLE, type BlockKind, type PageBlock } from '../pageDesign';
import MenuButton, { type MenuItem } from './MenuButton.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

/** What the page has, in order. */
const props = defineProps<{ pictures: Record<string, string>; upload: (file: File) => Promise<string> }>();
const blocks = defineModel<PageBlock[]>({ required: true });
const id = useId();
const list = ref<HTMLElement | null>(null);
const open = ref<number | null>(null);
const working = ref(false);

const icons: Record<BlockKind, Component> = {
  join: LogInIcon,
  players: UsersIcon,
  map: WorldIcon,
  text: TypeIcon,
  rules: ListOrderedIcon,
  gallery: ImagesIcon,
  links: LinkIcon,
  faq: MessageIcon,
};
const hints = { join: 'design.hint.join', players: 'design.hint.players', map: 'design.hint.map', rules: 'design.hint.rules', links: 'design.hint.links' } as const;
const hintOf = (kind: BlockKind) => (kind in hints ? t(hints[kind as keyof typeof hints]) : '');
const kindName = (block: PageBlock) => t(`design.block.${block.kind}`);
const nameOf = (block: PageBlock) => ('title' in block && block.title) || kindName(block);

const additions = computed<MenuItem[]>(() =>
  (Object.keys(NEW_BLOCKS) as BlockKind[])
    .filter((kind) => !SINGLE.includes(kind) || !blocks.value.some((block) => block.kind === kind))
    .map((kind) => ({ label: t(`design.block.${kind}`), icon: icons[kind], action: () => add(kind) })),
);

async function add(kind: BlockKind) {
  blocks.value.push(NEW_BLOCKS[kind]());
  open.value = blocks.value.length - 1;
  await nextTick();
  const last = list.value?.lastElementChild;
  last?.querySelector<HTMLElement>('input, textarea, button')?.focus();
  last?.scrollIntoView({ block: 'nearest' });
}

async function move(index: number, by: -1 | 1) {
  const [block] = blocks.value.splice(index, 1);
  if (!block) return;
  const to = index + by;
  blocks.value.splice(to, 0, block);
  if (open.value === index) open.value = to;
  else if (open.value === to) open.value = index;
  await nextTick();
  // Its buttons moved with it; at the end of the way, the other one.
  const buttons = list.value?.children[to]?.querySelectorAll<HTMLButtonElement>('[data-move]');
  const same = buttons?.[by === -1 ? 0 : 1];
  (same?.disabled ? buttons?.[by === -1 ? 1 : 0] : same)?.focus();
}

async function remove(index: number) {
  blocks.value.splice(index, 1);
  if (open.value === index) open.value = null;
  else if (open.value !== null && open.value > index) open.value -= 1;
  await nextTick();
  (list.value?.children[Math.min(index, blocks.value.length - 1)] as HTMLElement | undefined)?.querySelector<HTMLElement>('button')?.focus();
}

async function addPictures(block: PageBlock & { kind: 'gallery' }, event: Event) {
  const input = event.target as HTMLInputElement;
  const files = [...(input.files ?? [])].slice(0, MOST_ITEMS - block.images.length);
  input.value = '';
  working.value = true;
  for (const file of files) {
    try {
      const name = await props.upload(file);
      if (!block.images.includes(name)) block.images.push(name);
    } catch {
      toast('error', t('design.picture.failed'));
    }
  }
  working.value = false;
}
</script>

<template>
  <section>
    <h3 class="field-label m-0">{{ t('design.blocks') }}</h3>
    <p class="m-0 text-sm text-secondary">{{ t('design.blocksText') }}</p>
    <ul ref="list" class="m-0 mt-3 flex list-none flex-col gap-2 p-0">
      <li v-for="(block, i) in blocks" :key="i" class="rounded-xl border border-solid border-surface-5 bg-surface-2">
        <div class="flex items-center gap-1 p-1.5">
          <button
            type="button"
            class="head"
            :aria-expanded="open === i"
            :aria-controls="`${id}-${i}`"
            @click="open = open === i ? null : i"
          >
            <component :is="icons[block.kind]" class="size-icon-sm shrink-0 text-secondary" aria-hidden="true" />
            <span dir="auto" class="min-w-0 flex-1 truncate text-start">{{ nameOf(block) }}</span>
          </button>
          <button type="button" data-move class="icon-button" :disabled="i === 0" :aria-label="t('design.up', { name: nameOf(block) })" :title="t('design.up', { name: nameOf(block) })" @click="move(i, -1)">
            <ChevronUpIcon class="size-icon-sm" aria-hidden="true" />
          </button>
          <button type="button" data-move class="icon-button" :disabled="i === blocks.length - 1" :aria-label="t('design.down', { name: nameOf(block) })" :title="t('design.down', { name: nameOf(block) })" @click="move(i, 1)">
            <ChevronDownIcon class="size-icon-sm" aria-hidden="true" />
          </button>
          <button v-if="block.kind !== 'join'" type="button" class="icon-button" :aria-label="t('design.remove', { name: nameOf(block) })" :title="t('design.remove', { name: nameOf(block) })" @click="remove(i)">
            <TrashIcon class="size-icon-sm" aria-hidden="true" />
          </button>
        </div>

        <div v-if="open === i" :id="`${id}-${i}`" class="flex flex-col gap-3 border-0 border-t border-solid border-surface-5 p-3">
          <p v-if="hintOf(block.kind)" class="m-0 text-sm text-secondary">{{ hintOf(block.kind) }}</p>
          <div v-if="'title' in block">
            <label :for="`${id}-${i}-title`" class="field-label">{{ t('design.blockTitle') }}</label>
            <Input :id="`${id}-${i}-title`" v-model="block.title" wrapper-class="w-full" :maxlength="80" autocomplete="off" />
          </div>

          <div v-if="block.kind === 'text'">
            <label :for="`${id}-${i}-text`" class="field-label">{{ t('design.blockText') }}</label>
            <textarea :id="`${id}-${i}-text`" v-model="block.text" class="area" rows="5" maxlength="2000" dir="auto" />
          </div>

          <div v-else-if="block.kind === 'rules'">
            <label :for="`${id}-${i}-rules`" class="field-label">{{ t('design.rules') }}</label>
            <textarea
              :id="`${id}-${i}-rules`"
              :value="block.items.join('\n')"
              class="area"
              rows="6"
              dir="auto"
              @input="block.items = ($event.target as HTMLTextAreaElement).value.split('\n').slice(0, MOST_ITEMS)"
            />
          </div>

          <template v-else-if="block.kind === 'gallery'">
            <ul v-if="block.images.length" class="m-0 grid list-none grid-cols-3 gap-2 p-0">
              <li v-for="(image, j) in block.images" :key="image" class="relative">
                <img v-if="pictures[image]" :src="pictures[image]" alt="" class="block h-16 w-full rounded-lg object-cover" />
                <button type="button" class="drop" :aria-label="t('design.picture.remove', { number: j + 1 })" :title="t('design.picture.remove', { number: j + 1 })" @click="block.images.splice(j, 1)">
                  <XIcon class="size-4" aria-hidden="true" />
                </button>
              </li>
            </ul>
            <label v-if="block.images.length < MOST_ITEMS" class="upload" :class="working ? 'opacity-50' : ''">
              <input type="file" multiple accept="image/png,image/jpeg,image/webp,image/gif" class="sr-only" :disabled="working" @change="addPictures(block, $event)" />
              <PlusIcon class="size-icon-sm" aria-hidden="true" /> {{ t('design.picture.upload') }}
            </label>
          </template>

          <template v-else-if="block.kind === 'links'">
            <div v-for="(link, j) in block.links" :key="j" class="item">
              <div class="min-w-0 flex-1">
                <label :for="`${id}-${i}-${j}-label`" class="field-label">{{ t('design.linkLabel') }}</label>
                <Input :id="`${id}-${i}-${j}-label`" v-model="link.label" wrapper-class="w-full" :maxlength="80" autocomplete="off" />
                <label :for="`${id}-${i}-${j}-url`" class="field-label mt-2">{{ t('design.linkUrl') }}</label>
                <Input
                  :id="`${id}-${i}-${j}-url`"
                  v-model="link.url"
                  wrapper-class="w-full"
                  type="url"
                  placeholder="https://"
                  :maxlength="400"
                  :error="Boolean(link.url) && !isSecure(link.url)"
                  autocomplete="off"
                  :spellcheck="false"
                />
                <p v-if="link.url && !isSecure(link.url)" class="field-error" role="alert">{{ t('design.linkBad') }}</p>
              </div>
              <button type="button" class="icon-button" :aria-label="t('design.removeLink', { number: j + 1 })" :title="t('design.removeLink', { number: j + 1 })" @click="block.links.splice(j, 1)">
                <TrashIcon class="size-icon-sm" aria-hidden="true" />
              </button>
            </div>
            <Button class="self-start" :disabled="block.links.length >= MOST_ITEMS" @click="block.links.push({ label: '', url: '' })">
              <PlusIcon aria-hidden="true" /> {{ t('design.addLink') }}
            </Button>
          </template>

          <template v-else-if="block.kind === 'faq'">
            <div v-for="(item, j) in block.items" :key="j" class="item">
              <div class="min-w-0 flex-1">
                <label :for="`${id}-${i}-${j}-question`" class="field-label">{{ t('design.question') }}</label>
                <Input :id="`${id}-${i}-${j}-question`" v-model="item.question" wrapper-class="w-full" :maxlength="300" autocomplete="off" />
                <label :for="`${id}-${i}-${j}-answer`" class="field-label mt-2">{{ t('design.answer') }}</label>
                <textarea :id="`${id}-${i}-${j}-answer`" v-model="item.answer" class="area" rows="3" maxlength="2000" dir="auto" />
              </div>
              <button type="button" class="icon-button" :aria-label="t('design.removeQuestion', { number: j + 1 })" :title="t('design.removeQuestion', { number: j + 1 })" @click="block.items.splice(j, 1)">
                <TrashIcon class="size-icon-sm" aria-hidden="true" />
              </button>
            </div>
            <Button class="self-start" :disabled="block.items.length >= MOST_ITEMS" @click="block.items.push({ question: '', answer: '' })">
              <PlusIcon aria-hidden="true" /> {{ t('design.addQuestion') }}
            </Button>
          </template>
        </div>
      </li>
    </ul>
    <div class="mt-3">
      <MenuButton v-if="blocks.length < MOST_BLOCKS" align-start :label="t('design.add')" :items="additions">
        <PlusIcon aria-hidden="true" /> {{ t('design.add') }}
      </MenuButton>
      <p v-else class="m-0 text-sm text-secondary">{{ t('design.full', { count: MOST_BLOCKS }) }}</p>
    </div>
  </section>
</template>

<style scoped>
.head {
  display: flex;
  min-width: 0;
  flex: 1;
  align-items: center;
  gap: 0.625rem;
  border: 0;
  border-radius: 0.5rem;
  background: transparent;
  padding: 0.375rem 0.5rem;
  color: var(--color-text-primary);
  font: inherit;
  font-weight: 510;
  cursor: pointer;
}
.head:hover {
  background: var(--surface-4);
}
.item {
  display: flex;
  align-items: flex-start;
  gap: 0.5rem;
  border-bottom: 1px solid var(--surface-5);
  padding-bottom: 0.75rem;
}
.drop {
  position: absolute;
  top: 0.25rem;
  inset-inline-end: 0.25rem;
  display: flex;
  border: 0;
  border-radius: 0.375rem;
  background: rgb(0 0 0 / 0.7);
  padding: 0.25rem;
  color: #fff;
  cursor: pointer;
}
.upload {
  display: inline-flex;
  align-items: center;
  gap: 0.375rem;
  align-self: flex-start;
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
.upload:has(:focus-visible) {
  outline: 2px solid var(--color-brand);
  outline-offset: 2px;
}
</style>
