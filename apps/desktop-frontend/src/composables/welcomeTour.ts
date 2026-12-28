import { ref, watch, type Ref } from 'vue';

import { getSettings, saveSettings, setWelcomeTour, type Settings } from '../api';
import {
  INITIAL_TOUR_STATE,
  finish as finishTourState,
  nextStep,
  openTour,
  skipAll as skipAllState,
  skipStep,
  type TourState,
} from '../welcomeTour';
import { confirmRequest } from './feedback';
import { modalOpen } from './modal';
import { loaded, run, servers } from './servers';

/** Fewer options for someone who has never run a server. */
export const simpleMode = ref(false);
/** Whether the backend still has the welcome tour pending. */
export const welcomeTour = ref<Settings['welcomeTour']>('pending');
export const savingSimpleMode = ref(false);
export const tourState = ref<TourState>({ ...INITIAL_TOUR_STATE });

let returnFocus: HTMLElement | null = null;
/** Closed for this run only (the checkbox for "don't show this again" was unchecked). */
let sessionDismissed = false;
/** An existing user with servers is marked done without showing anything. */
let markingExisting = false;

export function applyTourSettings(settings: Pick<Settings, 'welcomeTour' | 'simpleMode'>): void {
  welcomeTour.value = settings.welcomeTour;
  simpleMode.value = settings.simpleMode;
}

function restoreFocus(): void {
  const target = returnFocus;
  returnFocus = null;
  if (!target || !target.isConnected) return;
  requestAnimationFrame(() => {
    if (target.isConnected) target.focus({ preventScroll: true });
  });
}

export function openWelcomeTour(): void {
  returnFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  sessionDismissed = false;
  tourState.value = openTour();
}

export function nextTourStep(): void {
  tourState.value = nextStep(tourState.value).state;
}

export function skipTourStep(): void {
  tourState.value = skipStep(tourState.value).state;
}

export function setTourDontShow(value: boolean): void {
  tourState.value = { ...tourState.value, dontShow: value };
}

export function setTourSimpleMode(value: boolean): void {
  tourState.value = { ...tourState.value, simpleMode: value };
}

export function skipAllTour(): void {
  const result = skipAllState(tourState.value);
  tourState.value = result.state;
  sessionDismissed = true;
  restoreFocus();
  if (result.persist?.welcomeTour !== 'skipped') return;
  void run(async () => {
    applyTourSettings(await setWelcomeTour('skipped'));
  });
}

export function finishTour(): void {
  const result = finishTourState(tourState.value);
  tourState.value = result.state;
  sessionDismissed = true;
  restoreFocus();
  const useSimple = result.persist?.simpleMode ?? false;
  void run(async () => {
    // Read first: saving must not lose the rest of the settings.
    const current = await getSettings();
    applyTourSettings(await saveSettings({ ...current, welcomeTour: 'done', simpleMode: useSimple }));
  });
}

/** Saves only simple mode, keeping every other setting as it is on disk. */
export async function toggleSimpleMode(): Promise<void> {
  if (savingSimpleMode.value) return;
  savingSimpleMode.value = true;
  try {
    const next = !simpleMode.value;
    await run(async () => {
      const current = await getSettings();
      applyTourSettings(await saveSettings({ ...current, simpleMode: next }));
    });
  } finally {
    savingSimpleMode.value = false;
  }
}

/**
 * Shows the tour by itself on a fresh start, and marks it done for someone
 * who already has servers from before the tour existed.
 */
export function autoStartWelcomeTour(
  ready: Ref<boolean>,
  loadingDone: Ref<boolean>,
  blocked: () => boolean = () => false,
): void {
  watch(
    [
      ready,
      loadingDone,
      loaded,
      () => servers.value.length,
      modalOpen,
      welcomeTour,
      () => confirmRequest.value !== null,
      () => blocked(),
    ],
    ([isReady, loadingFinished, serversLoaded, count, modal, status, confirming, isBlocked]) => {
      if (!isReady || !serversLoaded || !loadingFinished) return;
      if (status !== 'pending') return;
      if (isBlocked) return;
      if (count > 0) {
        if (tourState.value.open || markingExisting) return;
        markingExisting = true;
        // Existing user after an update: no interruption.
        welcomeTour.value = 'done';
        void setWelcomeTour('done').then(applyTourSettings, () => undefined);
        return;
      }
      if (modal || confirming) return;
      if (sessionDismissed || tourState.value.open) return;
      openWelcomeTour();
    },
    { immediate: true },
  );
}
