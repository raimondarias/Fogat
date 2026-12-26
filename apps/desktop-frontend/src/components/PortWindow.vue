<script setup lang="ts">
import { computed, ref } from 'vue';

import * as api from '../api';
import { run } from '../composables/servers';
import { t } from '../i18n';
import ChoiceCards from './ChoiceCards.vue';
import ModalWindow from './ModalWindow.vue';
import Button from '@fogat/ui/components/base/buttons/Button.vue';
import Input from '@fogat/ui/components/base/inputs/Input.vue';

/** An additional port: what it is for and where it leads in this PC. */
const props = defineProps<{ serverId: number; port: api.NetworkPort | 'new' | 'voice' }>();
const emit = defineEmits<{ close: []; saved: [voice: boolean] }>();

const old = typeof props.port === 'string' ? null : props.port;
const voice = props.port === 'voice';
const label = ref(old?.label ?? '');
const local = ref(old?.local ? String(old.local) : '');
const protocol = ref<'tcp' | 'udp' | 'both'>(old?.local ? (old.tcp && old.udp ? 'both' : old.udp ? 'udp' : 'tcp') : 'tcp');
const saving = ref(false);

const number = computed(() => (/^\d{1,5}$/.test(local.value.trim()) ? Number(local.value) : 0));
const valid = computed(() => voice || (number.value >= 1 && number.value <= 65535));
const protocols = computed(() => [
  { value: 'tcp' as const, label: 'TCP' },
  { value: 'udp' as const, label: 'UDP' },
  { value: 'both' as const, label: t('network.both') },
]);

async function save() {
  if (!valid.value || saving.value) return;
  saving.value = true;
  const input: api.NetworkPortInput = {
    public: old?.public ?? null,
    local: number.value,
    tcp: protocol.value !== 'udp',
    udp: protocol.value !== 'tcp',
    label: label.value.trim(),
    voice,
  };
  const worked = await run(() => api.networkSavePort(props.serverId, input), t(old ? 'settings.saved' : 'network.added'));
  saving.value = false;
  if (worked) emit('saved', voice);
}
</script>

<template>
  <ModalWindow :title="t(voice ? 'network.voiceOpen' : old ? 'network.editTitle' : 'network.add')" @close="saving || emit('close')">
    <form class="flex min-h-0 flex-col gap-5 overflow-y-auto p-6" novalidate @submit.prevent="save">
      <p v-if="voice" class="m-0 leading-relaxed text-secondary">{{ t('network.voiceText') }}</p>
      <template v-else>
        <div>
          <label for="port-label" class="field-label">{{ t('network.label') }}</label>
          <Input id="port-label" v-model="label" wrapper-class="w-full" :maxlength="40" :placeholder="t('network.labelExample')" autocomplete="off" />
        </div>
        <div>
          <label for="port-local" class="field-label">{{ t('network.local') }}</label>
          <Input id="port-local" v-model="local" wrapper-class="w-40" inputmode="numeric" :maxlength="5" autocomplete="off" aria-describedby="port-local-hint" />
          <p id="port-local-hint" class="field-hint">{{ t('network.localHint') }}</p>
        </div>
        <ChoiceCards v-model="protocol" :label="t('network.protocol')" :hint="t('network.protocolHint')" :options="protocols" />
      </template>
      <p class="m-0 text-sm leading-relaxed text-secondary">{{ t('network.warning') }}</p>
      <div class="flex flex-wrap justify-end gap-2">
        <Button :disabled="saving" @click="emit('close')">{{ t('common.cancel') }}</Button>
        <Button type="colored" native-type="submit" :loading="saving" :disabled="!valid || saving">
          {{ t(old ? 'common.save' : 'network.open') }}
        </Button>
      </div>
    </form>
  </ModalWindow>
</template>
