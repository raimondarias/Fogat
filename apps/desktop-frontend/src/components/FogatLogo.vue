<script setup lang="ts">
/** Wordmark in the chosen color: 35x15 pixel art, always at a whole scale. */
withDefaults(defineProps<{ scale?: number }>(), { scale: 3 });
</script>

<template>
  <svg
    viewBox="0 0 35 15"
    :width="35 * scale"
    :height="15 * scale"
    class="block shrink-0 text-contrast"
    shape-rendering="crispEdges"
    role="img"
    aria-label="Fogat"
  >
    <path fill="var(--color-brand)" d="M9 0h1v1h-1zM8 1h2v1h-2zM6 2h4v1h-4zM2 3h8v1h-8zM1 4h8v1h-8zM0 5h6v1h-6zM0 6h3v1h-3zM0 7h3v1h-3zM0 8h3v1h-3zM0 9h3v1h-3zM0 10h3v1h-3zM0 11h3v1h-3z" />
    <path fill="var(--color-spark)" d="M7 6h1v1h-1zM4 7h4v1h-4zM4 8h4v1h-4zM4 9h3v1h-3z" />
    <path fill="currentColor" d="M10 5h4v1h-4zM9 6h6v1h-6zM9 7h2v1h-2zM13 7h2v1h-2zM9 8h2v1h-2zM13 8h2v1h-2zM9 9h2v1h-2zM13 9h2v1h-2zM9 10h6v1h-6zM10 11h4v1h-4zM17 5h5v1h-5zM16 6h6v1h-6zM16 7h2v1h-2zM20 7h2v1h-2zM16 8h2v1h-2zM20 8h2v1h-2zM16 9h2v1h-2zM20 9h2v1h-2zM16 10h6v1h-6zM17 11h5v1h-5zM20 12h2v1h-2zM16 13h6v1h-6zM16 14h5v1h-5zM24 5h5v1h-5zM23 6h6v1h-6zM23 7h2v1h-2zM27 7h2v1h-2zM23 8h2v1h-2zM27 8h2v1h-2zM23 9h2v1h-2zM27 9h2v1h-2zM23 10h6v1h-6zM24 11h5v1h-5zM31 3h2v1h-2zM31 4h2v1h-2zM30 5h5v1h-5zM30 6h5v1h-5zM31 7h2v1h-2zM31 8h2v1h-2zM31 9h2v1h-2zM31 10h4v1h-4zM32 11h3v1h-3z" />
  </svg>
</template>
