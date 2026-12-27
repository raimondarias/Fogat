import { comma, formatLocale, s } from '../../i18n';
import type { Plan, Task } from '../../link';

export const ALL_DAYS = [0, 1, 2, 3, 4, 5, 6];

/** Name of a day from 0 (Monday) to 6. 5 January 2026 was a Monday. */
export function dayName(day: number, weekday: 'short' | 'long'): string {
  const name = new Intl.DateTimeFormat(formatLocale.value, { weekday }).format(new Date(2026, 0, 5 + day));
  return name.charAt(0).toUpperCase() + name.slice(1);
}

export function describeWhen({ when }: Plan): string {
  if (when.type === 'every')
    return when.minutes % 60 ? s('schedules.everyMinutes', { count: when.minutes }) : s('schedules.everyHours', { count: when.minutes / 60 });
  const time = new Intl.DateTimeFormat(formatLocale.value, { timeStyle: 'short' }).format(new Date(2026, 0, 5, 0, when.minute));
  if (when.days.length === ALL_DAYS.length) return s('schedules.everyDay', { time });
  const days = [...when.days].sort().map((day) => dayName(day, 'short'));
  return s('schedules.onDays', { days: days.join(comma.value), time });
}

export const describeAction = (plan: Plan): string => (plan.action === 'command' ? plan.command : s(`schedules.action.${plan.action}`));

export const newPlan = (): Plan => ({
  action: 'restart',
  when: { type: 'daily', minute: 300, days: [...ALL_DAYS] },
  command: '',
  warning: s('schedules.warningRestart'),
  enabled: true,
});
export const ideas = (): { id: string; label: string; plan: Plan }[] => {
  const every = (action: Plan['action'], minutes: number, command = ''): Plan => ({ action, when: { type: 'every', minutes }, command, warning: '', enabled: true });
  return [
    { id: 'restart', label: s('schedules.idea.restart'), plan: newPlan() },
    { id: 'backup', label: s('schedules.idea.backup'), plan: every('backup', 360) },
    { id: 'message', label: s('schedules.idea.message'), plan: every('command', 60, s('schedules.ideaMessage')) },
  ];
};
export type Editing = { task: Task | null; plan: Plan };
