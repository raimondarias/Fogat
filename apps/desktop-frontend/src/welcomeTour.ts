/**
 * Guided welcome for new people. No Vue here: every transition is plain data
 * so the tests can run it with Node.
 */
export const TOUR_STEPS = [
  { id: 'welcome', targets: [] },
  { id: 'create', targets: ['[data-tour="welcome-create"]', '[data-tour="nav-create"]'] },
  { id: 'startstop', targets: [] },
  { id: 'invite', targets: ['[data-tour="tab-friends"]'] },
  { id: 'content', targets: ['[data-tour="tab-content"]'] },
  { id: 'backups', targets: ['[data-tour="tab-backups"]'] },
  { id: 'phone', targets: ['[data-tour="nav-settings"]'] },
  { id: 'done', targets: [] },
] as const;

export type TourStep = (typeof TOUR_STEPS)[number];
export type TourStepId = TourStep['id'];
export const TOUR_LENGTH = TOUR_STEPS.length;
export const LAST_TOUR_INDEX = TOUR_LENGTH - 1;

export interface TourState {
  open: boolean;
  index: number;
  /** Write the skipped/done state when the tour closes. */
  dontShow: boolean;
  /** What the checkbox on the last step chooses. */
  simpleMode: boolean;
}

export const INITIAL_TOUR_STATE: Readonly<TourState> = {
  open: false,
  index: 0,
  dontShow: true,
  simpleMode: true,
};

export interface TourPersist {
  welcomeTour: 'done' | 'skipped';
  /** Only the last step changes it. */
  simpleMode?: boolean;
}

export interface TourResult {
  state: TourState;
  /** Settings to save, if any. */
  persist?: TourPersist;
}

export function openTour(): TourState {
  return { ...INITIAL_TOUR_STATE, open: true };
}

export const isLastStep = (state: TourState): boolean => state.index >= LAST_TOUR_INDEX;

const closed = (state: TourState): TourState => ({ ...state, open: false, index: 0 });

export function nextStep(state: TourState): TourResult {
  if (!state.open || state.index >= LAST_TOUR_INDEX) return { state };
  return { state: { ...state, index: state.index + 1 } };
}

/** Moves past the step on screen without saving anything. */
export function skipStep(state: TourState): TourResult {
  return nextStep(state);
}

/** Closes the tour. Without "don't show this again", it stays pending for next time. */
export function skipAll(state: TourState): TourResult {
  const result: TourResult = { state: closed(state) };
  if (state.dontShow) result.persist = { welcomeTour: 'skipped' };
  return result;
}

/** Finishes the tour and remembers the chosen interface mode. */
export function finish(state: TourState): TourResult {
  return {
    state: closed(state),
    persist: { welcomeTour: 'done', simpleMode: state.simpleMode },
  };
}

/** Sections of a server that are always shown in the simple interface. */
export const SIMPLE_SERVER_TABS = ['console', 'players', 'friends', 'content', 'backups', 'settings'] as const;
export type SimpleServerTab = (typeof SIMPLE_SERVER_TABS)[number];

export function isTabVisible(tab: string, simpleMode: boolean): boolean {
  return !simpleMode || (SIMPLE_SERVER_TABS as readonly string[]).includes(tab);
}

export interface TabGroupLike<T extends string = string> {
  readonly id: string;
  readonly title: string | null;
  readonly tabs: readonly T[];
}

/** The menu groups with the advanced sections removed in simple mode. */
export function visibleTabGroups<T extends string, G extends TabGroupLike<T>>(
  groups: readonly G[],
  simpleMode: boolean,
): G[] {
  if (!simpleMode) return [...groups];
  const visible: readonly string[] = SIMPLE_SERVER_TABS;
  return groups
    .map((group) => ({ ...group, tabs: group.tabs.filter((tab) => visible.includes(tab)) }))
    .filter((group) => group.tabs.length > 0) as unknown as G[];
}
