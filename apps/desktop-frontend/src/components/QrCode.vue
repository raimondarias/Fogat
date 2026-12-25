<script setup lang="ts">
import { encode } from 'uqr';
import { computed } from 'vue';

/** Always dark on white, with its margin: that is what cameras read best. */
const props = defineProps<{ text: string; label: string }>();
const code = computed(() => encode(props.text, { ecc: 'L', border: 3 }));
const path = computed(() =>
  code.value.data.flatMap((row, y) => row.map((dark, x) => (dark ? `M${x} ${y}h1v1h-1z` : ''))).join(''),
);
</script>

<template>
  <svg :viewBox="`0 0 ${code.size} ${code.size}`" shape-rendering="crispEdges" role="img" :aria-label="label" class="block rounded-2xl">
    <rect width="100%" height="100%" fill="#fff" />
    <path :d="path" fill="#15171b" />
  </svg>
</template>
