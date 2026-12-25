<script setup lang="ts">
import jsQR from 'jsqr';
import { onMounted, onUnmounted, ref } from 'vue';

import { t } from '../i18n';
import { isInvite } from '../link';

const emit = defineEmits<{ found: [text: string] }>();
const video = ref<HTMLVideoElement>();
const problem = ref<'' | 'camera' | 'other'>('');
const canvas = document.createElement('canvas');
let stream: MediaStream | undefined;
let timer: ReturnType<typeof setInterval> | undefined;
let gone = false;

function look() {
  const from = video.value;
  const pen = canvas.getContext('2d', { willReadFrequently: true });
  if (!from?.videoWidth || !pen) return;
  // The middle square, small: enough for the code and quick for the phone.
  const side = Math.min(from.videoWidth, from.videoHeight);
  const size = Math.min(side, 640);
  canvas.width = canvas.height = size;
  pen.drawImage(from, (from.videoWidth - side) / 2, (from.videoHeight - side) / 2, side, side, 0, 0, size, size);
  const text = jsQR(pen.getImageData(0, 0, size, size).data, size, size, { inversionAttempts: 'attemptBoth' })?.data;
  if (!text) return;
  if (isInvite(text)) {
    clearInterval(timer);
    emit('found', text);
  } else problem.value = 'other';
}

onMounted(async () => {
  try {
    stream = await navigator.mediaDevices.getUserMedia({ video: { facingMode: 'environment', width: { ideal: 1280 } } });
    if (gone || !video.value) return stop();
    video.value.srcObject = stream;
    await video.value.play();
    timer = setInterval(look, 150);
  } catch {
    problem.value = 'camera';
  }
});
function stop() {
  gone = true;
  clearInterval(timer);
  stream?.getTracks().forEach((track) => track.stop());
}
onUnmounted(stop);
</script>

<template>
  <div class="stack">
    <div v-if="problem !== 'camera'" class="frame">
      <video ref="video" muted playsinline :aria-label="t('pair.camera')" />
    </div>
    <p class="soft" aria-live="polite">
      {{ problem === 'camera' ? t('pair.noCamera') : problem === 'other' ? t('pair.otherCode') : t('pair.aim') }}
    </p>
  </div>
</template>

<style scoped>
.frame {
  aspect-ratio: 1;
  width: 100%;
  max-height: 55dvh;
  border-radius: 1rem;
  overflow: hidden;
  background: #000;
}
video {
  width: 100%;
  height: 100%;
  object-fit: cover;
}
</style>
