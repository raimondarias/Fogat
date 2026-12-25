<script setup lang="ts">
import { PackageClosedIcon } from '@orbiont/assets';
import { ref, watch } from 'vue';

const props = defineProps<{ url: string | null | undefined }>();
const broken = ref(false);
watch(
  () => props.url,
  () => (broken.value = false),
);
</script>

<template>
  <img v-if="url && !broken" :src="url" alt="" loading="lazy" class="shrink-0 rounded-xl object-cover" @error="broken = true" />
  <span v-else class="flex shrink-0 items-center justify-center rounded-xl bg-surface-4">
    <PackageClosedIcon class="size-1/2 text-secondary" aria-hidden="true" />
  </span>
</template>
