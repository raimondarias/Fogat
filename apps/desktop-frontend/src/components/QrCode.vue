<script setup lang="ts">
import { encode } from 'uqr';
import { computed } from 'vue';

/**
 * Pieces that join, with Fogat's symbol in the middle. Always dark on white and
 * without gaps between pieces: cameras, and the phone app's own reader, need it.
 */
const props = defineProps<{ text: string; label: string }>();

/** Free margin around it, and half the side of the plate with the symbol. */
const MARGIN = 4;
const PLATE = 8;
const EYE = 7;

const code = computed(() => {
  // `Q` recovers up to a quarter of the code: the plate hides about 8 %.
  const { size, data } = encode(props.text, { ecc: 'Q', border: 0 });
  const middle = (size - 1) / 2;
  const isEye = (x: number, y: number) => (x < EYE && y < EYE) || (x >= size - EYE && y < EYE) || (x < EYE && y >= size - EYE);
  const isPlate = (x: number, y: number) => Math.abs(x - middle) <= PLATE && Math.abs(y - middle) <= PLATE;
  const dark = (x: number, y: number) => Boolean(data[y]?.[x]) && !isEye(x, y) && !isPlate(x, y);

  let path = '';
  for (let y = 0; y < size; y++)
    for (let x = 0; x < size; x++) {
      if (!dark(x, y)) continue;
      const [up, right, down, left] = [dark(x, y - 1), dark(x + 1, y), dark(x, y + 1), dark(x - 1, y)];
      // A corner is round when nothing touches it.
      const corner = (free: boolean, to: string) => (free ? `a.5.5 0 0 1 ${to}` : '');
      const r = (free: boolean) => (free ? 0.5 : 0);
      const [a, b, c, d] = [!up && !left, !up && !right, !down && !right, !down && !left];
      path += `M${x + r(a)} ${y}H${x + 1 - r(b)}${corner(b, '.5 .5')}V${y + 1 - r(c)}${corner(c, '-.5 .5')}H${x + r(d)}${corner(d, '-.5-.5')}V${y + r(a)}${corner(a, '.5-.5')}z`;
    }
  return { size, middle, path, eyes: [[0, 0], [size - EYE, 0], [0, size - EYE]] as const };
});
</script>

<template>
  <svg :viewBox="`${-MARGIN} ${-MARGIN} ${code.size + MARGIN * 2} ${code.size + MARGIN * 2}`" role="img" :aria-label="label" class="block rounded-2xl bg-white">
    <path :d="code.path" fill="#15171b" />
    <template v-for="[x, y] in code.eyes" :key="`${x} ${y}`">
      <rect :x="x + 0.5" :y="y + 0.5" width="6" height="6" rx="1.7" fill="none" stroke="#15171b" />
      <rect :x="x + 2" :y="y + 2" width="3" height="3" rx="0.9" fill="#15171b" />
    </template>
    <rect :x="code.middle - PLATE + 0.5" :y="code.middle - PLATE + 0.5" :width="PLATE * 2" :height="PLATE * 2" rx="4" fill="#15171b" />
    <g :transform="`translate(${code.middle - 4.5} ${code.middle - 5.5})`" shape-rendering="crispEdges">
      <path fill="#ff6b1a" d="M9 0h1v1h-1zM8 1h2v1h-2zM6 2h4v1h-4zM2 3h8v1h-8zM1 4h8v1h-8zM0 5h6v1h-6zM0 6h3v6h-3z" />
      <path fill="#ffb020" d="M7 6h1v1h-1zM4 7h4v2h-4zM4 9h3v1h-3z" />
    </g>
  </svg>
</template>
