<script setup lang="ts">
import { watch } from 'vue';

import { loadSettingTexts, locale, s, sOptional } from '../i18n';

/** Only the person ticks it: nothing here does. */
const accepted = defineModel<boolean>({ required: true });
defineProps<{ bedrock?: boolean }>();
watch(locale, () => void loadSettingTexts().catch(() => undefined), { immediate: true });
</script>

<template>
  <div v-if="sOptional('eula.accept')">
    <label class="accept">
      <input v-model="accepted" type="checkbox" />
      <span>{{ s(bedrock ? 'eula.acceptBedrock' : 'eula.accept') }}</span>
    </label>
    <a href="https://aka.ms/MinecraftEULA" target="_blank" rel="noopener">{{ s('eula.read') }}</a>
    <a v-if="bedrock" href="https://go.microsoft.com/fwlink/?LinkId=521839" target="_blank" rel="noopener">{{ s('eula.privacy') }}</a>
  </div>
</template>

<style scoped>
.accept {
  display: flex;
  align-items: center;
  gap: 0.75rem;
  min-height: 2.75rem;
  color: var(--strong);
}
input {
  flex-shrink: 0;
  width: 1.5rem;
  height: 1.5rem;
  margin: 0;
  accent-color: var(--brand);
}
a {
  display: flex;
  align-items: center;
  min-height: 2.75rem;
  margin-inline-start: 2.25rem;
  color: var(--text);
  text-decoration: underline;
}
</style>
