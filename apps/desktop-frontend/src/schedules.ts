import type { Schedule, SchedulePlan, ScheduleWhen } from './api';
import { comma, formatLocale, t } from './i18n';

export const ALL_DAYS = [0, 1, 2, 3, 4, 5, 6];

/** Name of a day from 0 (Monday) to 6. */
export function dayName(day: number, style: 'short' | 'long'): string {
  // 5 January 2026 was a Monday.
  const name = new Intl.DateTimeFormat(formatLocale.value, { weekday: style }).format(new Date(2026, 0, 5 + day));
  return name.charAt(0).toUpperCase() + name.slice(1);
}

function timeOf(minute: number): string {
  return new Intl.DateTimeFormat(formatLocale.value, { timeStyle: 'short' }).format(new Date(2026, 0, 5, 0, minute));
}

export function describeWhen(when: ScheduleWhen): string {
  if (when.type === 'every') {
    return when.minutes % 60
      ? t('schedules.everyMinutes', { count: when.minutes })
      : t('schedules.everyHours', { count: when.minutes / 60 });
  }
  const time = timeOf(when.minute);
  if (when.days.length === ALL_DAYS.length) return t('schedules.everyDay', { time });
  const days = [...when.days].sort((a, b) => a - b).map((day) => dayName(day, 'short'));
  return t('schedules.onDays', { days: days.join(comma.value), time });
}

export function describeAction(plan: SchedulePlan): string {
  return plan.action === 'command' ? plan.command : t(`schedules.action.${plan.action}`);
}

export function nextRun({ plan, since }: Pick<Schedule, 'plan' | 'since'>, now = new Date()): Date | null {
  const { when } = plan;
  if (when.type === 'every') {
    return new Date(Math.max(since * 1000 + when.minutes * 60_000, now.getTime()));
  }
  for (let ahead = 0; ahead <= 7; ahead++) {
    const date = new Date(now.getFullYear(), now.getMonth(), now.getDate() + ahead, 0, when.minute);
    if (date > now && when.days.includes((date.getDay() + 6) % 7)) return date;
  }
  return null;
}

/** "today, 17:30", "tomorrow, 5:00" or the date. */
export function formatMoment(date: Date, now = new Date()): string {
  const midnight = (value: Date) => new Date(value.getFullYear(), value.getMonth(), value.getDate()).getTime();
  const days = Math.round((midnight(date) - midnight(now)) / 86_400_000);
  const time = new Intl.DateTimeFormat(formatLocale.value, { timeStyle: 'short' }).format(date);
  const day =
    Math.abs(days) <= 1
      ? new Intl.RelativeTimeFormat(formatLocale.value, { numeric: 'auto' }).format(days, 'day')
      : new Intl.DateTimeFormat(formatLocale.value, { weekday: 'short', day: 'numeric', month: 'short' }).format(date);
  return `${day}${comma.value.replace('、', ' ')}${time}`;
}
