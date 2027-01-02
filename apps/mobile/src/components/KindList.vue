<script setup lang="ts">
import { ChevronRight } from 'lucide-vue-next';
import { computed } from 'vue';

import { problem, s } from '../i18n';
import { isMojangs } from '../kinds';
import type { Creating } from '../link';
import Scene from './Scene.vue';

/** What a server can be. */
const props = defineProps<{ creating: Creating; current?: string; only?: string[] }>();
const emit = defineEmits<{ choose: [kind: string] }>();
/** New engines whose rough edges are still being found. */
const isExperimental = (one: string) => ['Soulshale', 'Horizon', 'Arclight', 'Folia', 'Sponge', 'Chorus'].includes(one);
/** With `only`, in its order, and nothing the PC does not have. */
const kinds = computed(() => props.only?.filter((one) => props.creating.kinds.includes(one)) ?? props.creating.kinds);
</script>

<template>
  <ul class="stack">
    <li v-for="one in kinds" :key="one">
      <button type="button" class="kind" :disabled="isMojangs(one) && creating.bedrockProblem !== null" @click="emit('choose', one)">
        <span class="scene"><Scene :of="one" lit /></span>
        <span class="row below">
          <span class="grow">
            <span class="title">{{ one }}<span v-if="isExperimental(one)" class="small badge">{{ s('create.experimental') }}</span><span v-if="one === current" class="small badge now">{{ s('software.current') }}</span></span>
            <span class="soft small line">{{ s(`kind.${one.toLowerCase()}`) }}</span>
            <span v-if="isMojangs(one) && creating.bedrockProblem" class="small line warn">{{ problem(creating.bedrockProblem) }}</span>
          </span>
          <ChevronRight :size="18" class="soft flip" aria-hidden="true" />
        </span>
      </button>
    </li>
  </ul>
</template>

<style scoped>
.kind {
  display: block;
  width: 100%;
  border: 1px solid var(--line);
  border-radius: 1.25rem;
  background: var(--card);
  overflow: hidden;
  text-align: start;
}
.kind:disabled .scene {
  opacity: 0.45;
}
.scene {
  display: block;
  height: 4rem;
}
.below {
  padding: 0.625rem 0.875rem 0.75rem;
}
.title {
  display: block;
  color: var(--strong);
  font-weight: 600;
}
.line {
  display: block;
}
.badge {
  margin-inline-start: 0.5rem;
  border: 1px solid currentcolor;
  border-radius: 0.375rem;
  padding: 0 0.375rem;
  color: var(--warn);
}
.warn {
  color: var(--warn);
}
.now {
  color: var(--good);
}
</style>
