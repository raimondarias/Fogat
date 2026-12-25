<script setup lang="ts">
import { Package } from 'lucide-vue-next';
import { ref, watch } from 'vue';

const props = defineProps<{ url?: string | null }>();
const broken = ref(false);
watch(
  () => props.url,
  () => (broken.value = false),
);
</script>

<template>
  <img v-if="url && !broken" :src="url" alt="" width="40" height="40" loading="lazy" referrerpolicy="no-referrer" class="icon-box" @error="broken = true" />
  <span v-else class="icon-box soft" aria-hidden="true"><Package :size="20" /></span>
</template>

<style scoped>
.icon-box {
  display: grid;
  place-items: center;
  flex-shrink: 0;
  width: 2.5rem;
  height: 2.5rem;
  border-radius: 0.75rem;
  background: var(--raised);
  object-fit: cover;
}
</style>
