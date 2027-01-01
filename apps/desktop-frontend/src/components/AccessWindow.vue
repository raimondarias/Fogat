<script setup lang="ts">
import { computed, ref } from 'vue';

import { isDiscordId, PERMISSIONS, PROFILE_NAMES, PROFILES, profileOf, type Permission, type Profile } from '../access';
import * as api from '../api';
import { run } from '../composables/servers';
import { formatDate, t } from '../i18n';
import ChoiceCards from './ChoiceCards.vue';
import ModalWindow from './ModalWindow.vue';
import Notice from './Notice.vue';
import Select from './Select.vue';
import Toggle from './Toggle.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

/** Invites someone to a server, or changes what they may do in it. */
const props = defineProps<{ serverId: number; guest: api.Guest | null; known: string[] }>();
const emit = defineEmits<{ close: []; saved: [overview: api.GuestsOverview]; linked: [overview: api.GuestsOverview] }>();

/** With a link, which needs to know nothing of the person, or for one Discord account. */
const by = ref<'link' | 'id'>('link');
const byLink = computed(() => !props.guest && by.value === 'link');
const person = ref(props.guest?.person ?? '');
const may = ref<Permission[]>([...(props.guest?.may ?? PROFILES.moderator)]);
/** Chosen by hand: it stays, also while the permissions are those of a profile. */
const custom = ref(false);
const profile = computed<Profile>({
  get: () => (custom.value ? 'custom' : profileOf(may.value)),
  set: (name) => {
    custom.value = name === 'custom';
    if (name !== 'custom') may.value = [...PROFILES[name]];
  },
});
function set(what: Permission, on: boolean) {
  may.value = PERMISSIONS.filter((one) => (one === what ? on : may.value.includes(one)));
}

const DAYS = ['1', '7', '30', '90'];
const until = ref(props.guest?.until ? 'same' : 'never');
const ends = computed(() => [
  { value: 'never', label: t('access.until.never') },
  ...(props.guest?.until ? [{ value: 'same', label: formatDate(new Date(props.guest.until * 1000).toISOString(), true) }] : []),
  ...DAYS.map((days) => ({ value: days, label: t(`access.until.${days}` as 'access.until.1') })),
]);
const seconds = () =>
  until.value === 'never' ? null : until.value === 'same' ? (props.guest?.until ?? null) : Math.floor(Date.now() / 1000) + Number(until.value) * 86_400;

const problem = computed(() => {
  if (props.guest || byLink.value || !person.value.trim()) return '';
  if (!isDiscordId(person.value)) return t('access.idWrong');
  return props.known.includes(person.value.trim()) ? t('access.idKnown') : '';
});
const valid = computed(() => (byLink.value || Boolean(person.value.trim())) && !problem.value);
const saving = ref(false);
async function save() {
  if (!valid.value || saving.value) return;
  saving.value = true;
  if (byLink.value) await run(async () => emit('linked', await api.guestLink(props.serverId, may.value, seconds())));
  else await run(
    async () => emit('saved', await api.guestSave(props.serverId, person.value.trim(), may.value, seconds())),
    t(props.guest ? 'access.changed' : 'access.sent'),
  );
  saving.value = false;
}
</script>

<template>
  <ModalWindow :title="guest ? t('access.editTitle', { name: guest.name ?? guest.person }) : t('access.add')" @close="emit('close')">
    <form class="flex min-h-0 flex-col" novalidate @submit.prevent="save">
      <div class="flex min-h-0 flex-col gap-6 overflow-y-auto p-6">
        <div v-if="!guest">
          <ChoiceCards v-model="by" :label="t('access.how')" :options="[{ value: 'link', label: t('access.byLink') }, { value: 'id', label: t('access.byId') }]" />
          <p v-if="byLink" class="field-hint">{{ t('access.linkHint') }}</p>
        </div>
        <div v-if="!guest && !byLink">
          <label for="access-id" class="field-label">{{ t('access.id') }}</label>
          <Input id="access-id" v-model="person" wrapper-class="w-full" inputmode="numeric" placeholder="123456789012345678" autocomplete="off" :maxlength="24" :error="Boolean(problem)" aria-describedby="access-id-hint" />
          <p v-if="problem" class="field-error" role="alert">{{ problem }}</p>
          <p id="access-id-hint" class="field-hint">{{ t('access.idHint') }}</p>
        </div>

        <ChoiceCards v-model="profile" :label="t('access.profile')" :options="PROFILE_NAMES.map((value) => ({ value, label: t(`access.profile.${value}`) }))" :columns="2" />

        <div role="group" :aria-label="t('access.may')">
          <h3 class="m-0 font-semibold text-contrast">{{ t('access.may') }}</h3>
          <ul class="m-0 mt-1 list-none p-0">
            <li v-for="one in PERMISSIONS" :key="one" class="row !flex-nowrap">
              <div class="min-w-0 flex-1">
                <p class="m-0 font-semibold text-contrast">{{ t(`access.may.${one}`) }}</p>
                <p class="m-0 text-sm text-secondary">{{ t(`access.may.${one}Text`) }}</p>
              </div>
              <Toggle :model-value="may.includes(one)" :label="t(`access.may.${one}`)" @update:model-value="set(one, $event)" />
            </li>
          </ul>
        </div>
        <Notice v-if="may.includes('content')" kind="warning">{{ t('access.contentWarning') }}</Notice>

        <div>
          <label for="access-until" class="field-label">{{ t('access.until') }}</label>
          <Select id="access-until" v-model="until" :options="ends" />
        </div>
        <p class="m-0 text-sm leading-relaxed text-secondary">{{ t('access.never') }}</p>
      </div>
      <footer class="flex justify-end gap-2 border-0 border-t border-solid border-surface-5 px-6 py-4">
        <Button @click="emit('close')">{{ t('common.cancel') }}</Button>
        <Button type="colored" native-type="submit" :loading="saving" :disabled="!valid || saving">{{ guest ? t('common.save') : t(byLink ? 'access.linkCreate' : 'access.send') }}</Button>
      </footer>
    </form>
  </ModalWindow>
</template>
