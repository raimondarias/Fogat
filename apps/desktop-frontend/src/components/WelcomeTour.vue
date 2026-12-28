<script setup lang="ts">
import {
  ArchiveIcon,
  CheckCircleIcon,
  HeartHandshakeIcon,
  PackageClosedIcon,
  PlayIcon,
  PlusIcon,
  XIcon,
} from '@orbiont/assets';
import { computed, nextTick, onBeforeUnmount, onMounted, ref, useId, watch, type Component } from 'vue';
import { useRouter } from 'vue-router';

import Button from '@fogat/ui/components/base/buttons/Button.vue';
import PhoneIcon from '../assets/phone.svg';
import { calm } from '../composables/appearance';
import { confirmRequest } from '../composables/feedback';
import { modalOpen } from '../composables/modal';
import {
  finishTour,
  nextTourStep,
  setTourDontShow,
  setTourSimpleMode,
  skipAllTour,
  skipTourStep,
  tourState,
} from '../composables/welcomeTour';
import { locale, t, type TextKey } from '../i18n';
import { TOUR_LENGTH, TOUR_STEPS, isLastStep, type TourStep, type TourStepId } from '../welcomeTour';
import PixelBanner from './PixelBanner.vue';

interface Box {
  left: number;
  top: number;
  width: number;
  height: number;
}

const MARGIN = 12;
const GAP = 14;

const router = useRouter();
const headingId = useId();
const card = ref<HTMLElement | null>(null);
const heading = ref<HTMLElement | null>(null);
const placed = ref(false);
const cardStyle = ref<Record<string, string>>({});
const hole = ref<Box | null>(null);
const topbarBottom = ref(48);
const viewport = ref({ width: window.innerWidth, height: window.innerHeight });

/** A window over the tour pauses it, whether it is one of ours or a native dialog. */
const paused = computed(() => modalOpen.value || confirmRequest.value !== null);
const visible = computed(() => tourState.value.open && !paused.value);

function clampIndex(index: number): number {
  if (!Number.isFinite(index)) return 0;
  return Math.min(Math.max(0, Math.trunc(index)), TOUR_LENGTH - 1);
}
function clamp(value: number, min: number, max: number): number {
  return Math.min(Math.max(value, min), Math.max(min, max));
}

const stepIndex = computed(() => clampIndex(tourState.value.index));
const step = computed<TourStep>(() => TOUR_STEPS[stepIndex.value] ?? TOUR_STEPS[0]);
const stepNumber = computed(() => stepIndex.value + 1);
const last = computed(() => isLastStep(tourState.value));
const title = computed(() => t(`tour.${step.value.id}.title` as TextKey));
const body = computed(() => t(`tour.${step.value.id}.body` as TextKey));
const stepText = computed(() => t('tour.step', { current: stepNumber.value, total: TOUR_LENGTH }));
const announcement = computed(() => `${stepText.value}. ${title.value}`);
const progress = computed(() => `${(stepNumber.value / TOUR_LENGTH) * 100}%`);

const icons: Record<Exclude<TourStepId, 'welcome'>, Component | string> = {
  create: PlusIcon,
  startstop: PlayIcon,
  invite: HeartHandshakeIcon,
  content: PackageClosedIcon,
  backups: ArchiveIcon,
  phone: PhoneIcon,
  done: CheckCircleIcon,
};
const stepIcon = computed(() => (step.value.id === 'welcome' ? null : icons[step.value.id]));

function boxStyle(box: Box): Record<string, string> {
  return {
    left: `${box.left}px`,
    top: `${box.top}px`,
    width: `${box.width}px`,
    height: `${box.height}px`,
  };
}
const ringStyle = computed(() => (hole.value ? boxStyle(hole.value) : undefined));

/** What is dimmed around the highlighted target, keeping the top bar clear. */
const dimBoxes = computed<Box[]>(() => {
  const width = viewport.value.width;
  const height = viewport.value.height;
  const top = topbarBottom.value;
  if (width <= 0 || height <= 0) return [];
  const box = hole.value;
  if (!box) return [{ left: 0, top, width, height: Math.max(0, height - top) }];
  const right = box.left + box.width;
  const bottom = box.top + box.height;
  return [
    { left: 0, top, width, height: Math.max(0, box.top - top) },
    { left: 0, top: bottom, width, height: Math.max(0, height - bottom) },
    { left: 0, top: box.top, width: box.left, height: box.height },
    { left: right, top: box.top, width: Math.max(0, width - right), height: box.height },
  ].filter((part) => part.width > 0 && part.height > 0);
});

function findTarget(targetStep: TourStep, topbar = topbarBottom.value): HTMLElement | null {
  for (const selector of targetStep.targets) {
    const element = document.querySelector<HTMLElement>(selector);
    if (!element) continue;
    const rect = element.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) continue;
    if (rect.bottom <= topbar || rect.top >= window.innerHeight) continue;
    if (rect.right <= 0 || rect.left >= window.innerWidth) continue;
    return element;
  }
  return null;
}

function bringTargetIntoView(): void {
  const target = findTarget(step.value);
  if (!target) return;
  target.scrollIntoView({
    block: 'nearest',
    inline: 'nearest',
    behavior: calm.value ? 'auto' : 'smooth',
  });
}

async function place(): Promise<void> {
  await nextTick();
  const element = card.value;
  if (!element || !tourState.value.open || paused.value) return;

  const width = element.offsetWidth;
  const height = element.offsetHeight;
  if (!width || !height) return;

  const bar = document.querySelector<HTMLElement>('.frame > header');
  const topbar = bar ? clamp(bar.getBoundingClientRect().bottom, 0, window.innerHeight) : 48;
  const viewWidth = window.innerWidth;
  const viewHeight = window.innerHeight;
  const maxLeft = Math.max(MARGIN, viewWidth - width - MARGIN);
  const maxTop = Math.max(topbar + MARGIN, viewHeight - height - MARGIN);
  const centeredLeft = () => clamp((viewWidth - width) / 2, MARGIN, maxLeft);
  const centeredTop = () => clamp(topbar + (viewHeight - topbar - height) / 2, topbar + MARGIN, maxTop);

  const target = findTarget(step.value, topbar);
  const rect = target?.getBoundingClientRect() ?? null;
  let highlight: Box | null = null;
  let left = centeredLeft();
  let top = centeredTop();

  if (rect) {
    const padding = 4;
    const hl = Math.max(0, rect.left - padding);
    const ht = Math.max(topbar, rect.top - padding);
    const hr = Math.min(viewWidth, rect.right + padding);
    const hb = Math.min(viewHeight, rect.bottom + padding);
    if (hr > hl && hb > ht) {
      highlight = { left: hl, top: ht, width: hr - hl, height: hb - ht };
      const rightSpace = viewWidth - hr - GAP - MARGIN;
      const leftSpace = hl - GAP - MARGIN;
      const belowSpace = viewHeight - hb - GAP - MARGIN;
      const aboveSpace = ht - GAP - MARGIN - topbar;
      const centerX = hl + (hr - hl) / 2;
      const sideTop = clamp(ht + (hb - ht) / 2 - height / 2, topbar + MARGIN, maxTop);
      let fits = true;
      if (rightSpace >= width && leftSpace >= width) {
        left = centerX <= viewWidth / 2 ? hr + GAP : hl - GAP - width;
        top = sideTop;
      } else if (rightSpace >= width) {
        left = hr + GAP;
        top = sideTop;
      } else if (leftSpace >= width) {
        left = hl - GAP - width;
        top = sideTop;
      } else if (belowSpace >= height) {
        left = clamp(centerX - width / 2, MARGIN, maxLeft);
        top = hb + GAP;
      } else if (aboveSpace >= height) {
        left = clamp(centerX - width / 2, MARGIN, maxLeft);
        top = ht - GAP - height;
      } else {
        fits = false;
      }
      if (!fits) {
        left = centeredLeft();
        top = centeredTop();
      }
    }
  }

  left = Math.round(clamp(left, MARGIN, maxLeft));
  top = Math.round(clamp(top, topbar + MARGIN, maxTop));
  hole.value = highlight;
  topbarBottom.value = topbar;
  viewport.value = { width: viewWidth, height: viewHeight };
  cardStyle.value = { left: `${left}px`, top: `${top}px` };
  placed.value = true;
}

let frame = 0;
function schedulePlace(): void {
  if (!visible.value || frame) return;
  frame = requestAnimationFrame(() => {
    frame = 0;
    if (visible.value) void place();
  });
}

function onKeydown(event: KeyboardEvent): void {
  if (event.key !== 'Escape' || event.defaultPrevented) return;
  if (!tourState.value.open || paused.value) return;
  event.preventDefault();
  skipAllTour();
}

function createFirst(): void {
  finishTour();
  void router.push('/create');
}

watch(
  () => [tourState.value.open, tourState.value.index, paused.value] as const,
  async ([open, , hidden]) => {
    if (!open || hidden) {
      placed.value = false;
      return;
    }
    placed.value = false;
    bringTargetIntoView();
    await nextTick();
    await place();
    if (tourState.value.open && !paused.value) heading.value?.focus({ preventScroll: true });
  },
  { flush: 'post' },
);

watch(locale, schedulePlace);

onMounted(() => {
  document.addEventListener('keydown', onKeydown);
  window.addEventListener('resize', schedulePlace);
  document.addEventListener('scroll', schedulePlace, true);
});
onBeforeUnmount(() => {
  document.removeEventListener('keydown', onKeydown);
  window.removeEventListener('resize', schedulePlace);
  document.removeEventListener('scroll', schedulePlace, true);
  if (frame) cancelAnimationFrame(frame);
});
</script>

<template>
  <Teleport to="body">
    <div v-if="visible" class="welcome-tour pointer-events-none fixed inset-0 z-40" :class="{ 'tour-calm': calm }">
      <div class="sr-only" aria-live="polite" aria-atomic="true">{{ announcement }}</div>

      <template v-if="placed">
        <div v-for="(box, index) in dimBoxes" :key="index" class="tour-dim fixed" :style="boxStyle(box)" aria-hidden="true" />
        <div v-if="hole" class="tour-ring fixed rounded-2xl" :style="ringStyle" aria-hidden="true" />
      </template>

      <section
        ref="card"
        role="dialog"
        aria-modal="false"
        :aria-labelledby="headingId"
        class="tour-card pointer-events-auto fixed overflow-y-auto rounded-2xl border border-solid border-surface-5 bg-surface-2 p-5 text-primary shadow-2xl"
        :class="placed ? 'is-placed' : ''"
        :style="cardStyle"
      >
        <div class="flex items-start justify-between gap-3">
          <p class="m-0 pt-1 text-xs font-semibold uppercase tracking-wide text-secondary">{{ stepText }}</p>
          <button
            type="button"
            class="icon-button -me-1 -mt-1"
            :aria-label="t('tour.skipAll')"
            :title="t('tour.skipAll')"
            @click="skipAllTour"
          >
            <XIcon class="size-icon-sm" aria-hidden="true" />
          </button>
        </div>

        <div
          class="tour-progress mt-2 h-1.5 w-full overflow-hidden rounded-full bg-surface-4"
          role="progressbar"
          :aria-label="t('tour.progress')"
          aria-valuemin="1"
          :aria-valuemax="TOUR_LENGTH"
          :aria-valuenow="stepNumber"
          :aria-valuetext="stepText"
        >
          <div
            class="h-full rounded-full bg-brand transition-[width] duration-200"
            :class="{ '!transition-none': calm }"
            :style="{ width: progress }"
          />
        </div>

        <div class="tour-hero">
          <PixelBanner v-if="step.id === 'welcome'" scene="welcome" animated class="absolute inset-0" />
          <component :is="stepIcon" v-else-if="stepIcon" class="size-8 text-brand" aria-hidden="true" />
        </div>

        <div :key="step.id" class="mt-4">
          <h2 :id="headingId" ref="heading" tabindex="-1" class="tour-title m-0 text-lg font-bold text-contrast">{{ title }}</h2>
          <p class="m-0 mt-1.5 leading-relaxed text-secondary">{{ body }}</p>
          <label v-if="last" class="mt-4 flex cursor-pointer items-start gap-3">
            <input
              type="checkbox"
              class="check mt-0.5"
              :checked="tourState.simpleMode"
              @change="setTourSimpleMode(($event.target as HTMLInputElement).checked)"
            />
            <span class="min-w-0">
              <span class="block font-semibold text-contrast">{{ t('tour.simple') }}</span>
              <span class="mt-0.5 block text-sm leading-snug text-secondary">{{ t('tour.simpleHint') }}</span>
            </span>
          </label>
        </div>

        <footer class="mt-4 flex flex-col gap-3 border-0 border-t border-solid border-surface-5 pt-3">
          <label v-if="!last" class="flex cursor-pointer items-center gap-2.5 text-sm text-secondary">
            <input
              type="checkbox"
              class="check"
              :checked="tourState.dontShow"
              @change="setTourDontShow(($event.target as HTMLInputElement).checked)"
            />
            <span>{{ t('tour.dontShow') }}</span>
          </label>
          <div class="flex flex-wrap items-center gap-2">
            <button v-if="!last" type="button" class="link-button me-auto text-sm" @click="skipAllTour">
              {{ t('tour.skipAll') }}
            </button>
            <div class="flex flex-wrap items-center gap-2" :class="last ? 'ms-auto' : ''">
              <template v-if="!last">
                <Button size="sm" @click="skipTourStep">{{ t('tour.skipStep') }}</Button>
                <Button type="colored" size="sm" @click="nextTourStep">{{ t('tour.next') }}</Button>
              </template>
              <template v-else>
                <Button size="sm" @click="finishTour">{{ t('common.close') }}</Button>
                <Button type="colored" size="sm" @click="createFirst">
                  <PlusIcon aria-hidden="true" /> {{ t('tour.createFirst') }}
                </Button>
              </template>
            </div>
          </div>
        </footer>
      </section>
    </div>
  </Teleport>
</template>

<style scoped>
.tour-card {
  width: min(380px, calc(100vw - 2rem));
  max-height: calc(100vh - 5rem);
  opacity: 0;
  visibility: hidden;
  transition: opacity 0.16s ease-out;
}
.tour-card.is-placed {
  opacity: 1;
  visibility: visible;
}
.tour-calm .tour-card {
  transition: none;
}
.tour-hero {
  position: relative;
  display: flex;
  height: 4rem;
  align-items: center;
  justify-content: center;
  margin-top: 1rem;
  overflow: hidden;
  border-radius: 0.875rem;
  background: color-mix(in srgb, var(--color-brand) 12%, var(--surface-3));
}
.tour-dim {
  background: rgb(0 0 0 / 0.45);
}
.tour-ring {
  border: 2px solid var(--color-brand);
  box-shadow:
    0 0 0 4px color-mix(in srgb, var(--color-brand) 28%, transparent),
    0 0 18px color-mix(in srgb, var(--color-brand) 35%, transparent);
  animation: tour-pulse 1.8s ease-in-out infinite;
}
.tour-calm .tour-ring {
  animation: none;
}
.tour-title {
  border-radius: 0.375rem;
}
@keyframes tour-pulse {
  0%,
  100% {
    box-shadow:
      0 0 0 4px color-mix(in srgb, var(--color-brand) 28%, transparent),
      0 0 14px color-mix(in srgb, var(--color-brand) 30%, transparent);
  }
  50% {
    box-shadow:
      0 0 0 7px color-mix(in srgb, var(--color-brand) 16%, transparent),
      0 0 26px color-mix(in srgb, var(--color-brand) 46%, transparent);
  }
}
@media (prefers-reduced-motion: reduce) {
  .tour-card {
    transition: none;
  }
  .tour-ring {
    animation: none;
  }
}
</style>
