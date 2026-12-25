<script setup lang="ts">
import { computed, h, type FunctionalComponent } from 'vue';

import { parseNotes, type Inline } from '../notes';

const props = defineProps<{ notes: string }>();
const blocks = computed(() => parseNotes(props.notes));

/** Text only, never HTML. Only a few named links can be opened, so addresses are written out. */
const Pieces: FunctionalComponent<{ content: Inline[] }> = ({ content }) =>
  content.map((piece) => {
    if (piece.type === 'bold') return h('strong', { class: 'font-semibold text-contrast' }, piece.text);
    if (piece.type === 'code') return h('code', { class: 'rounded bg-surface-4 px-1 text-[0.875em]' }, piece.text);
    return piece.type === 'link' ? `${piece.text} (${piece.url})` : piece.text;
  });
</script>

<template>
  <div class="flex max-w-prose flex-col gap-2 break-words leading-relaxed text-secondary">
    <template v-for="(block, index) in blocks" :key="index">
      <h5 v-if="block.type === 'heading'" class="m-0 text-base font-semibold text-contrast" :class="index ? 'mt-2' : ''">
        <Pieces :content="block.content" />
      </h5>
      <ul v-else-if="block.type === 'list'" class="m-0 flex list-disc flex-col gap-1 pl-5">
        <li v-for="(item, at) in block.items" :key="at"><Pieces :content="item" /></li>
      </ul>
      <p v-else class="m-0"><Pieces :content="block.content" /></p>
    </template>
  </div>
</template>
