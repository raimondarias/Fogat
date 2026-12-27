<script setup lang="ts">
import { problem, t } from '../i18n';

/** A server the PC is still downloading. How far it is, only its text says. */
defineProps<{ progress?: string | null }>();
</script>

<template>
  <div class="installing">
    <p v-if="progress" class="soft small">{{ problem(progress) }}</p>
    <div class="track" role="progressbar" :aria-label="t('status.installing')"><span /></div>
  </div>
</template>

<style scoped>
.installing {
  display: flex;
  flex-direction: column;
  gap: 0.5rem;
  overflow-wrap: anywhere;
}
.track {
  height: 0.375rem;
  border-radius: 1rem;
  background: var(--raised);
  overflow: hidden;
}
.track > span {
  display: block;
  width: 40%;
  height: 100%;
  border-radius: inherit;
  background: var(--brand);
  animation: slide 1.4s ease-in-out infinite;
}
@keyframes slide {
  from {
    transform: translateX(calc(var(--way) * -100%));
  }
  to {
    transform: translateX(calc(var(--way) * 250%));
  }
}
</style>
