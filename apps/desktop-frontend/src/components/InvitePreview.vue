<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, shallowRef, watch } from 'vue';

import type { PageInvitation } from '../api';
import { locale, rtl } from '../i18n';
import type { PageDesign } from '../pageDesign';
import { tidy } from '../../../join/invite.js';
import pageStyle from '../../../join/style.css?url&no-inline';
import { showInvitation, translator, type Translate } from '../../../join/view.js';

/** The real invitation page, drawn by its own code, only to be looked at. */
const props = defineProps<{ invitation: PageInvitation; design: PageDesign; pictures: Record<string, string>; label: string }>();

const words = import.meta.glob<Record<string, string>>('../../../join/locales/*.json', { import: 'default' });
const host = ref<HTMLElement | null>(null);
const translate = shallowRef<Translate | null>(null);
const page = document.createElement('div');
let waiting = 0;

watch(
  locale,
  async (language) => {
    const load = words[`../../../join/locales/${language}.json`];
    if (load) translate.value = translator(await load());
  },
  { immediate: true },
);

function draw() {
  waiting = 0;
  // As it would arrive to the page.
  const invitation = tidy({ ...props.invitation, design: props.design, players: { online: 3, most: 20 } });
  if (!invitation || !translate.value) return;
  page.dir = rtl.value ? 'rtl' : 'ltr';
  showInvitation(page, {
    t: translate.value,
    invitation,
    said: 'example',
    picture: (name) => props.pictures[name] ?? '',
    // Modrinth is not asked at every change.
    find: async () => ({ mods: [], gone: 0 }),
  });
}
const later = () => (waiting ||= requestAnimationFrame(draw));
watch(() => [props.invitation, props.design, props.pictures, translate.value], later, { deep: true });

onMounted(() => {
  const shadow = host.value?.attachShadow({ mode: 'open' });
  if (!shadow) return;
  // From a file: the installed app blocks the styles written while it runs.
  const style = document.createElement('link');
  style.rel = 'stylesheet';
  style.href = pageStyle;
  page.style.minHeight = '100%';
  // Nothing here can be used: neither its links nor its buttons.
  page.inert = true;
  shadow.append(style, page);
  draw();
});
onBeforeUnmount(() => cancelAnimationFrame(waiting));
</script>

<template>
  <div ref="host" class="block h-full" role="img" :aria-label="label" />
</template>
