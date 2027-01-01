<script setup lang="ts">
import { computed, ref } from 'vue';

import { isDiscordId, PERMISSIONS, PROFILES, profileOf, type Profile } from '../../../../desktop-frontend/src/access';
import Sheet from '../../components/Sheet.vue';
import Switch from '../../components/Switch.vue';
import { confirm, run } from '../../feedback';
import { native } from '../../here';
import { formatDate, s, t } from '../../i18n';
import type { Permission } from '../../link';
import type { Guest, Guests } from './access';

/** Invites someone, or changes what they may do. */
const props = defineProps<{ server: number; guest: Guest | null; known: string[] }>();
const emit = defineEmits<{ saved: [next: Guests]; linked: [next: Guests]; changed: []; close: [] }>();

/** With a link, which needs to know nothing of the person, or for one Discord account. */
const by = ref<'link' | 'id'>('link');
const byLink = computed(() => !props.guest && by.value === 'link');
const id = ref('');
const may = ref<Permission[]>([...(props.guest?.may ?? PROFILES.moderator)]);
const custom = ref(false);
const profile = computed<Profile>(() => (custom.value ? 'custom' : profileOf(may.value)));
function pick(name: Profile) {
  custom.value = name === 'custom';
  if (name !== 'custom') may.value = [...PROFILES[name]];
}
function allow(what: Permission, yes: boolean) {
  custom.value = false;
  // In their order, which is how the sets are compared and shown.
  may.value = PERMISSIONS.filter((one) => (one === what ? yes : may.value.includes(one)));
}
const DAYS = ['1', '7', '30', '90'] as const;
/** `kept` is the date it already had. */
const until = ref<'never' | 'kept' | (typeof DAYS)[number]>(props.guest?.until ? 'kept' : 'never');
function end(): number | null {
  if (until.value === 'never') return null;
  if (until.value === 'kept') return props.guest?.until ?? null;
  return Math.floor(Date.now() / 1000) + Number(until.value) * 86_400;
}

const wrong = computed(() => {
  if (props.guest || byLink.value || !id.value.trim()) return '';
  if (!isDiscordId(id.value)) return s('access.idWrong');
  return props.known.includes(id.value.trim()) ? s('access.idKnown') : '';
});
const working = ref(false);
const blocked = computed(() => working.value || !may.value.length || !!wrong.value || (!props.guest && !byLink.value && !id.value.trim()));
const called = computed(() => props.guest?.name ?? props.guest?.person ?? '');

async function save() {
  if (blocked.value) return;
  working.value = true;
  if (byLink.value) await run(async () => emit('linked', await native<Guests>('guest_link', { server: props.server, may: may.value, until: end() })));
  else await run(async () => {
    const person = props.guest?.person ?? id.value.trim();
    emit('saved', await native<Guests>('guest_save', { server: props.server, person, may: may.value, until: end() }));
  }, s(props.guest ? 'access.changed' : 'access.sent'));
  working.value = false;
}
async function remove() {
  if (!props.guest || !(await confirm({ title: s('phones.removeTitle', { name: called.value }), text: s('access.removeText'), yes: s('phones.remove'), danger: true }))) return;
  working.value = true;
  await run(async () => emit('saved', await native<Guests>('guest_remove', { server: props.server, person: props.guest!.person })), s('phones.removed', { name: called.value }));
  working.value = false;
}
async function forget(device: number) {
  if (await run(() => native('guest_forget_device', { device }), s('access.deviceRemoved', { name: called.value }))) {
    emit('changed');
    emit('close');
  }
}
</script>

<template>
  <Sheet :title="guest ? s('access.editTitle', { name: called }) : s('access.add')" tall @close="emit('close')">
    <form class="stack" @submit.prevent="save">
      <div v-if="!guest">
        <label for="by" class="label">{{ s('access.how') }}</label>
        <select id="by" v-model="by" class="field" :aria-describedby="byLink ? 'by-help' : undefined">
          <option value="link">{{ s('access.byLink') }}</option>
          <option value="id">{{ s('access.byId') }}</option>
        </select>
        <p v-if="byLink" id="by-help" class="small hint soft">{{ s('access.linkHint') }}</p>
      </div>
      <div v-if="!guest && !byLink">
        <label for="person" class="label">{{ s('access.id') }}</label>
        <input id="person" v-model="id" class="field" type="text" inputmode="numeric" maxlength="24" autocomplete="off" aria-describedby="person-help" :aria-invalid="!!wrong" />
        <p id="person-help" class="small hint" :class="wrong ? 'bad' : 'soft'">{{ wrong || s('access.idHint') }}</p>
      </div>
      <div>
        <label for="profile" class="label">{{ s('access.profile') }}</label>
        <select id="profile" class="field" :value="profile" @change="pick(($event.target as HTMLSelectElement).value as Profile)">
          <option v-for="name in ['moderator', 'developer', 'admin', 'custom']" :key="name" :value="name">{{ s(`access.profile.${name}`) }}</option>
        </select>
      </div>
      <ul class="list" :aria-label="s('access.may')">
        <li v-for="what in PERMISSIONS" :key="what">
          <label class="item row">
            <span class="grow"><span class="name">{{ s(`access.may.${what}`) }}</span><span class="soft small name">{{ s(`access.may.${what}Text`) }}</span></span>
            <Switch :model-value="may.includes(what)" @update:model-value="allow(what, $event)" />
          </label>
        </li>
      </ul>
      <p v-if="may.includes('content')" class="card warn">{{ s('access.contentWarning') }}</p>
      <p class="soft small">{{ s('access.never') }}</p>
      <div>
        <label for="until" class="label">{{ s('access.until') }}</label>
        <select id="until" v-model="until" class="field">
          <option v-if="guest?.until" value="kept">{{ formatDate(guest.until * 1000) }}</option>
          <option value="never">{{ s('access.until.never') }}</option>
          <option v-for="days in DAYS" :key="days" :value="days">{{ s(`access.until.${days}`) }}</option>
        </select>
      </div>
      <button type="submit" class="button main wide" :disabled="blocked">{{ guest ? t('save.save') : s(byLink ? 'access.linkCreate' : 'access.send') }}</button>
    </form>
    <template v-if="guest">
      <ul v-if="guest.devices.length" class="list" :aria-label="s('access.devices', { count: guest.devices.length })">
        <li v-for="device in guest.devices" :key="device.id" class="item row">
          <span class="grow cut">{{ device.label }}</span>
          <button type="button" class="button" @click="forget(device.id)">{{ s('phones.remove') }}</button>
        </li>
      </ul>
      <button type="button" class="button danger wide" :disabled="working" @click="remove">{{ s('phones.remove') }}</button>
    </template>
  </Sheet>
</template>

<style scoped>
.label {
  display: block;
  margin-bottom: 0.5rem;
  color: var(--strong);
  font-weight: 500;
}
.name {
  display: block;
}
.hint {
  margin-top: 0.5rem;
}
.warn {
  color: var(--warn);
}
.bad {
  color: var(--bad);
}
</style>
