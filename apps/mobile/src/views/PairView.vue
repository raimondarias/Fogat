<script setup lang="ts">
import { LoaderCircle, QrCode, Share, Smartphone } from 'lucide-vue-next';
import { computed, onMounted, ref } from 'vue';

import Logo from '../components/Logo.vue';
import Scene from '../components/Scene.vue';
import Scanner from '../components/Scanner.vue';
import Sheet from '../components/Sheet.vue';
import { thisDevice } from '../device';
import { canHost, openHere } from '../here';
import { locale, t } from '../i18n';
import { isInvite, link, pair, type PairProblem } from '../link';
import { needsInstall } from '../push';

const props = defineProps<{ invite: string }>();
const emit = defineEmits<{ used: []; done: []; shared: [] }>();

const step = ref<'start' | 'name' | 'working' | 'waiting'>('start');
const scanning = ref(false);
const text = ref('');
const name = ref(thisDevice());
const number = ref('');
const wrong = ref<PairProblem | ''>('');
const pasted = computed(() => text.value.trim());

function use(invite: string) {
  scanning.value = false;
  text.value = invite;
  wrong.value = '';
  step.value = 'name';
}
onMounted(() => {
  if (props.invite) use(props.invite);
  // It works once: coming back here must not offer it again.
  emit('used');
});

async function go() {
  if (!isInvite(pasted.value)) {
    wrong.value = 'link';
    step.value = 'start';
    return;
  }
  wrong.value = '';
  step.value = 'working';
  try {
    await pair(pasted.value, name.value.trim() || thisDevice(), (n) => {
      number.value = n;
      step.value = 'waiting';
    });
    emit('done');
  } catch (error) {
    wrong.value = (error as Error).message as PairProblem;
    text.value = '';
    step.value = 'start';
  }
}
</script>

<template>
  <main class="page pair">
    <div class="art"><Scene of="welcome" alive /></div>
    <Logo :scale="4" />

    <Transition name="ahead" mode="out-in">
    <section v-if="step === 'start'" class="stack big arrive">
      <div class="stack">
        <h1>{{ t(link.pcs.length ? 'pcs.add' : 'pair.title') }}</h1>
        <p class="soft">{{ t('pair.text') }}</p>
      </div>
      <p v-if="link.removed && !link.removedGuest" class="card warning" role="alert">{{ t('pair.removed', { pc: link.removed }) }}</p>
      <p v-if="wrong" class="card warning" role="alert">{{ t(`pair.problem.${wrong}`) }}</p>
      <p v-if="needsInstall()" class="card row"><Share :size="22" aria-hidden="true" /><span class="grow">{{ t('pair.install') }}</span></p>
      <button type="button" class="button main wide" @click="scanning = true"><QrCode :size="20" aria-hidden="true" /> {{ t('pair.scan') }}</button>
      <button v-if="canHost" type="button" class="button wide" @click="openHere(link.pcs, locale)"><Smartphone :size="20" aria-hidden="true" /> {{ t('pcs.hereText') }}</button>
      <form class="stack" @submit.prevent="pasted && use(pasted)">
        <label for="invite" class="soft small">{{ t('pair.paste') }}</label>
        <div class="row">
          <input id="invite" v-model="text" class="field" type="text" autocomplete="off" autocapitalize="none" spellcheck="false" placeholder="https://app.xero.lol/#…" />
          <button type="submit" class="button" :disabled="!pasted">{{ t('common.next') }}</button>
        </div>
      </form>
      <section v-if="!link.pcs.length" class="card stack">
        <h2>{{ t('shared.invited') }}</h2>
        <p class="soft small">{{ t('shared.text') }}</p>
        <button type="button" class="button" @click="emit('shared')">{{ t('shared.signIn') }}</button>
      </section>
      <button v-if="link.pcs.length" type="button" class="button wide" @click="emit('done')">{{ t('common.cancel') }}</button>
    </section>

    <form v-else-if="step === 'name'" class="stack big arrive" @submit.prevent="go">
      <div class="stack">
        <h1>{{ t('pair.nameTitle') }}</h1>
        <p class="soft">{{ t('pair.nameText') }}</p>
      </div>
      <input v-model="name" class="field" type="text" maxlength="40" autocomplete="off" :aria-label="t('pair.nameTitle')" />
      <button type="submit" class="button main wide">{{ t('pair.connect') }}</button>
      <button type="button" class="button wide" @click="step = 'start'">{{ t('common.cancel') }}</button>
    </form>

    <section v-else class="stack big" aria-live="polite">
      <template v-if="step === 'waiting'">
        <h1>{{ t('pair.waitTitle') }}</h1>
        <p class="soft">{{ t('pair.waitText') }}</p>
        <p class="number"><span v-for="(digit, i) in number" :key="i" :style="{ animationDelay: `${i * 0.05}s` }">{{ digit }}</span></p>
      </template>
      <p v-else class="row soft"><LoaderCircle class="spin" :size="22" aria-hidden="true" /> {{ t('pair.working') }}</p>
    </section>
    </Transition>

    <Transition name="sheet" appear>
    <Sheet v-if="scanning" :title="t('pair.scan')" @close="scanning = false">
      <Scanner @found="use" />
      <button type="button" class="button wide" @click="scanning = false">{{ t('common.cancel') }}</button>
    </Sheet>
    </Transition>
  </main>
</template>

<style scoped>
.pair {
  min-height: 100%;
  padding-top: 0;
  display: flex;
  flex-direction: column;
  gap: 1.75rem;
}
/* From side to side, whatever the page's margins are. */
.art {
  width: 100vw;
  height: calc(11rem + var(--safe-top));
  margin-inline-start: calc(50% - 50vw);
  overflow: hidden;
}
.big {
  gap: 1.25rem;
}
.warning {
  background: var(--bad-back);
  border-color: transparent;
  color: var(--strong);
}
.number {
  font-size: 3rem;
  font-weight: 600;
  line-height: 1.2;
  font-variant-numeric: tabular-nums;
  color: var(--strong);
}
.number span {
  display: inline-block;
  min-width: 0.3em;
  animation: digit 0.5s var(--spring) backwards;
}
@keyframes digit {
  from {
    opacity: 0;
    transform: translateY(0.4em) scale(0.6);
  }
}
</style>
