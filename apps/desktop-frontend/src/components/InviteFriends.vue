<script setup lang="ts">
import { PaletteIcon, UsersIcon } from '@orbiont/assets';
import { computed, ref, watch } from 'vue';

import * as api from '../api';
import { run, useServer } from '../composables/servers';
import { isBedrock } from '../composables/serverTabs';
import { t, tn } from '../i18n';
import CopyField from './CopyField.vue';
import PageDesigner from './PageDesigner.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';

/** `address` is the one under xero.lol; `other`, the one from playit.gg. */
const props = defineProps<{ serverId: number; address: string | null; other: string | null }>();
const { record } = useServer(() => props.serverId);

const invitation = ref<api.Invitation | null>(null);
const working = ref(false);
const designing = ref(false);
const modded = computed(() => Boolean(invitation.value?.mods || invitation.value?.others.length));
const possible = computed(() => Boolean(props.address || (props.other && !isBedrock(record.value?.kind))));

async function load() {
  try {
    invitation.value = await api.getInvitation(props.serverId, props.other);
  } catch {
    // Without it, the addresses of the page are still useful.
    invitation.value = null;
  }
}
watch(() => [props.serverId, props.address, props.other], load, { immediate: true });

async function share(shared: boolean) {
  working.value = true;
  await run(() => api.shareInvitation(props.serverId, shared));
  await load();
  working.value = false;
}
</script>

<template>
  <section v-if="invitation" class="panel mt-4">
    <h2 class="panel-title">{{ t('invite.title') }}</h2>
    <p class="m-0 mt-1 max-w-2xl leading-relaxed text-secondary">{{ t(modded ? 'invite.text' : 'invite.textPlain') }}</p>
    <p v-if="!possible" class="m-0 mt-4 text-secondary">{{ t('invite.noAddress') }}</p>
    <template v-else>
      <template v-if="invitation.link">
        <CopyField :value="invitation.link" primary class="mt-4" />
        <p class="m-0 mt-3 text-sm text-secondary">
          <template v-if="invitation.mods">{{ tn('invite.mods', invitation.mods) }} </template>
          {{ t(invitation.live ? 'invite.live' : 'invite.fixed') }}
        </p>
      </template>
      <template v-else>
        <Button type="colored" class="mt-4" :loading="working" @click="share(true)">
          <UsersIcon aria-hidden="true" /> {{ t('invite.create') }}
        </Button>
        <p class="m-0 mt-3 text-sm text-secondary">{{ t('invite.public') }}</p>
      </template>
      <p v-if="invitation.others.length" class="m-0 mt-2 break-words text-sm text-secondary">
        {{ t('invite.others', { names: invitation.others.join(', ') }) }}
      </p>

      <div v-if="invitation.live" class="mt-4 flex flex-wrap gap-2">
        <Button :title="t('design.text')" @click="designing = true"><PaletteIcon aria-hidden="true" /> {{ t('design.open') }}</Button>
        <Button v-if="invitation.link" :disabled="working" @click="share(false)">{{ t('invite.stop') }}</Button>
      </div>
    </template>
  </section>
  <PageDesigner v-if="designing" :server-id="serverId" @close="designing = false" />
</template>
