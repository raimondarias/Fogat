import assert from 'node:assert/strict';
import { test } from 'node:test';

import {
  INITIAL_TOUR_STATE,
  SIMPLE_SERVER_TABS,
  TOUR_LENGTH,
  finish,
  isLastStep,
  isTabVisible,
  nextStep,
  openTour,
  skipAll,
  skipStep,
  visibleTabGroups,
  type TourState,
} from '../src/welcomeTour.ts';

const opened = (): TourState => openTour();

test('opens at the first step with both checkboxes checked', () => {
  const state = opened();
  assert.equal(state.open, true);
  assert.equal(state.index, 0);
  assert.equal(state.dontShow, true);
  assert.equal(state.simpleMode, true);
  assert.equal(isLastStep(state), false);
  assert.equal(isLastStep({ ...state, index: TOUR_LENGTH - 1 }), true);
});

test('next moves one step at a time and stops on the last step', () => {
  let state = opened();
  for (let index = 1; index < TOUR_LENGTH; index++) {
    const result = nextStep(state);
    state = result.state;
    assert.equal(state.index, index);
    assert.equal(result.persist, undefined);
  }
  assert.equal(isLastStep(state), true);
  const stayed = nextStep(state);
  assert.equal(stayed.state.index, TOUR_LENGTH - 1);
  assert.equal(stayed.persist, undefined);
});

test('next does nothing when the tour is closed', () => {
  const closed = { ...INITIAL_TOUR_STATE };
  assert.deepEqual(nextStep(closed), { state: closed });
});

test('skip step moves to the next step without saving', () => {
  const start = opened();
  const result = skipStep(start);
  assert.equal(result.state.open, true);
  assert.equal(result.state.index, 1);
  assert.equal(result.persist, undefined);
});

test('skip all saves skipped only when "don\'t show this again" is checked', () => {
  const withChecked = skipAll({ ...opened(), index: 3, dontShow: true, simpleMode: false });
  assert.equal(withChecked.state.open, false);
  assert.equal(withChecked.state.index, 0);
  assert.deepEqual(withChecked.persist, { welcomeTour: 'skipped' });
  assert.equal(withChecked.persist?.simpleMode, undefined);

  const unchecked = skipAll({ ...opened(), index: 3, dontShow: false, simpleMode: true });
  assert.equal(unchecked.state.open, false);
  assert.equal(unchecked.state.index, 0);
  assert.equal(unchecked.persist, undefined);
});

test('finish closes the tour and saves done with the chosen interface mode', () => {
  const simple = finish({ ...opened(), index: TOUR_LENGTH - 1, simpleMode: true });
  assert.equal(simple.state.open, false);
  assert.equal(simple.state.index, 0);
  assert.deepEqual(simple.persist, { welcomeTour: 'done', simpleMode: true });

  const full = finish({ ...opened(), index: TOUR_LENGTH - 1, simpleMode: false });
  assert.deepEqual(full.persist, { welcomeTour: 'done', simpleMode: false });
});

test('simple interface keeps only the essential server tabs', () => {
  assert.deepEqual([...SIMPLE_SERVER_TABS], ['console', 'players', 'friends', 'content', 'backups', 'settings']);
  for (const tab of SIMPLE_SERVER_TABS) {
    assert.equal(isTabVisible(tab, true), true);
    assert.equal(isTabVisible(tab, false), true);
  }
  for (const tab of ['metrics', 'files', 'worlds', 'schedules', 'properties', 'startup', 'gamerules', 'network']) {
    assert.equal(isTabVisible(tab, true), false);
    assert.equal(isTabVisible(tab, false), true);
  }
});

test('visible tab groups drop hidden tabs and empty groups', () => {
  const groups = [
    { id: 'nav-main', title: null, tabs: ['console', 'metrics', 'players', 'friends'] },
    { id: 'nav-content', title: 'nav.group.content', tabs: ['files', 'content', 'worlds'] },
    { id: 'nav-care', title: 'nav.group.care', tabs: ['backups', 'schedules', 'settings'] },
  ] as const;

  assert.deepEqual(visibleTabGroups(groups, true), [
    { id: 'nav-main', title: null, tabs: ['console', 'players', 'friends'] },
    { id: 'nav-content', title: 'nav.group.content', tabs: ['content'] },
    { id: 'nav-care', title: 'nav.group.care', tabs: ['backups', 'settings'] },
  ]);

  assert.deepEqual(visibleTabGroups(groups, false), groups);
  assert.deepEqual(visibleTabGroups([{ id: 'only', title: null, tabs: ['metrics'] }], true), []);
});
