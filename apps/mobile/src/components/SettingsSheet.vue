<script setup lang="ts">
import { ClipboardList, Link } from 'lucide-vue-next';

import { confirm, run } from '../feedback';
import { app, inside, native } from '../here';
import { LANGUAGES, locale, setLocale, t, type Locale } from '../i18n';
import { link, unpair } from '../link';
import { push, turnOff, turnOn } from '../push';
import AccountCard from './AccountCard.vue';
import Sheet from './Sheet.vue';

const emit = defineEmits<{ close: []; addresses: [] }>();

const copyLog = () => run(async () => navigator.clipboard.writeText(await native<string>('here_log')), t('common.copied'));

async function leave() {
  emit('close');
  if (await confirm({ title: t('settings.leaveTitle', { pc: link.pc }), text: t('settings.leaveText'), yes: t('settings.leave'), danger: true })) await unpair();
}
</script>

<template>
  <Sheet :title="t('settings.title')" @close="emit('close')">
    <div v-if="!inside && !link.guest && push !== 'unknown'" class="row">
      <div class="grow">
        <p>{{ t('notices.title') }}</p>
        <p class="soft small">{{ t(app && push === 'unsupported' ? 'notices.unsupported.here' : `notices.${push}`) }}</p>
      </div>
      <button v-if="push === 'on'" type="button" class="button" :disabled="link.phase !== 'online'" @click="run(turnOff)">{{ t('notices.turnOff') }}</button>
      <button v-else-if="push === 'off'" type="button" class="button" :disabled="link.phase !== 'online'" @click="run(turnOn)">{{ t('notices.turnOn') }}</button>
    </div>
    <div class="row">
      <label for="language" class="grow">{{ t('settings.language') }}</label>
      <select id="language" class="field language" :value="locale" @change="run(() => setLocale(($event.target as HTMLSelectElement).value as Locale))">
        <option v-for="l in LANGUAGES" :key="l.value" :value="l.value">{{ l.label }}</option>
      </select>
    </div>
    <div v-if="!inside && !link.guest" class="row">
      <div class="grow">
        <p class="cut" dir="auto">{{ link.pc }}</p>
        <p v-if="link.phase === 'online'" class="soft small">{{ t(`role.${link.role}`) }}</p>
      </div>
      <button type="button" class="button danger" @click="leave">{{ t('settings.leave') }}</button>
    </div>
    <AccountCard v-if="app" />
    <button v-if="app" type="button" class="button wide" @click="emit('addresses')"><Link :size="20" aria-hidden="true" />{{ t('here.addresses') }}</button>
    <button v-if="app" type="button" class="button wide" @click="copyLog"><ClipboardList :size="20" aria-hidden="true" />{{ t('here.log') }}</button>
    <button type="button" class="button wide" @click="emit('close')">{{ t('common.close') }}</button>
  </Sheet>
</template>

<style scoped>
.language {
  width: auto;
}
</style>
