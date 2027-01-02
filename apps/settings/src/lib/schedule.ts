/** Times at which a rule applies or a space turns on. Decides like `schedule.rs` in the core crate. */
import { t } from './i18n';
import { formatDate } from './logic';
import type { Schedule } from './types';

export const DAYS = [t('Mon'), t('Tue'), t('Wed'), t('Thu'), t('Fri'), t('Sat'), t('Sun')];
export const WORK_HOURS: Schedule = { days: [1, 2, 3, 4, 5], from: '09:00', to: '17:00' };
const KNOWN_DAYS: Record<string, string> = { '1,2,3,4,5': t('Mon to Fri'), '6,7': t('Sat and Sun'), '1,2,3,4,5,6,7': t('Every day') };

const DAY = 24 * 60;
const MS_PER_MINUTE = 60_000;

/** Minutes since 1970 on the clock of this computer. Counts the hour that a clock change skips. */
export const minutesOf = (date: Date): number =>
  Date.UTC(date.getFullYear(), date.getMonth(), date.getDate(), date.getHours(), date.getMinutes()) / MS_PER_MINUTE;

/** `09:30` as minutes since midnight. */
function minutes(text: string): number | null {
  const [, hour, minute] = /^(\d{1,2}):(\d{1,2})$/.exec(text) ?? [];
  const [h, m] = [Number(hour), Number(minute)];
  return h < 24 && m < 60 ? h * 60 + m : null;
}

const pad = (n: number, length = 2) => String(n).padStart(length, '0');
/** A day counted since 1970, such as `2026-12-30`. */
const nameOfDay = (day: number): string => new Date(day * DAY * MS_PER_MINUTE).toISOString().slice(0, 10);
/** The local day of `date`, likewise. */
export const dayOf = (date: Date): string => `${pad(date.getFullYear(), 4)}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;

/** The same day in full, or null if there is none. `2026-1-5` counts too. */
function readDay(text: string): string | null {
  const [, year, month, day] = /^(\d{4})-(\d{1,2})-(\d{1,2})$/.exec(text) ?? [];
  if (!year || Number(year) < 1970) return null;
  const full = [year, pad(Number(month)), pad(Number(day))].join('-');
  return dayOf(new Date(Number(year), Number(month) - 1, Number(day))) === full ? full : null;
}

function numberOfDay(text = ''): number | null {
  const day = readDay(text);
  return day ? Date.parse(day) / MS_PER_MINUTE / DAY : null;
}

/** Whether it may begin on this day, counted since 1970. */
function isOn({ days, first_day, last_day }: Schedule, day: number): boolean {
  const text = nameOfDay(day);
  const [first, last] = [first_day && readDay(first_day), last_day && readDay(last_day)];
  // An unreadable limit must not turn into none.
  if (first === null || last === null) return false;
  // 1970 began on a Thursday.
  return days.includes(((day + 3) % 7) + 1) && (!first || text >= first) && (!last || text <= last);
}

function coversMinute(schedule: Schedule, now: number): boolean {
  const [from, to] = [minutes(schedule.from), minutes(schedule.to)];
  if (from === null || to === null) return false;
  const [day, minute] = [Math.floor(now / DAY), now % DAY];
  if (from < to) return isOn(schedule, day) && minute >= from && minute < to;
  // Past midnight it still belongs to the day on which it began.
  return (isOn(schedule, day) && minute >= from) || (isOn(schedule, day - 1) && minute < to);
}

export const covers = (schedule: Schedule, now: Date): boolean => coversMinute(schedule, minutesOf(now));

/** When it begins or ends next, both as from `minutesOf`, or null. Where one day goes over into the next, nothing changes. */
export function nextChange(schedule: Schedule, after: number): number | null {
  const [from, to] = [minutes(schedule.from), minutes(schedule.to)];
  if (from === null || to === null) return null;
  const until = from < to ? to : to + DAY;
  // A night may have begun on the day before.
  const yesterday = Math.floor(after / DAY) - 1;
  const first = Math.max(numberOfDay(schedule.first_day) ?? yesterday, yesterday);
  const last = numberOfDay(schedule.last_day) ?? first;
  const week = Array.from({ length: 9 }, (_, i) => first + i);
  const lastWeek = Array.from({ length: 8 }, (_, i) => last - 7 + i).filter((day) => day >= first);
  const changes = [...week, ...lastWeek]
    .filter((day) => isOn(schedule, day))
    .flatMap((day) => [day * DAY + from, day * DAY + until])
    .filter((at) => at > after && coversMinute(schedule, at) !== coversMinute(schedule, at - 1));
  return changes.length > 0 ? Math.min(...changes) : null;
}

/** Why it can never be on, in words, or an empty string. */
export function scheduleProblem({ days, from, to, first_day, last_day }: Schedule): string {
  if (minutes(from) === null || minutes(to) === null) return t('Enter when it starts and ends');
  if (!days.some((d) => d >= 1 && d <= 7)) return t('Choose at least one day');
  const [first, last] = [first_day && readDay(first_day), last_day && readDay(last_day)];
  if (first === null || last === null) return t('Enter a valid date');
  return first && last && first > last ? t('The last day is before the first') : '';
}

/** Without dates that are not set, as the core crate writes it. */
export function cleanSchedule({ first_day, last_day, ...rest }: Schedule): Schedule {
  return { ...rest, ...(first_day ? { first_day } : {}), ...(last_day ? { last_day } : {}) };
}

/** Such as `Mon to Fri, 09:00 to 17:00, until 3 Jan 2027`. */
export function describeSchedule(schedule: Schedule, formatTime = (time: string) => time, formatDay = formatDate): string {
  const { days, from, to, first_day = '', last_day = '' } = schedule;
  const sorted = [...new Set(days)].sort((a, b) => a - b);
  const names = KNOWN_DAYS[sorted.join()] ?? sorted.map((d) => DAYS[d - 1]).join(', ');
  const time = from === to ? t('all day') : t('{0} to {1}', formatTime(from), formatTime(to));
  const dates =
    first_day && first_day === last_day
      ? t('only on {0}', formatDay(first_day))
      : [first_day && t('from {0}', formatDay(first_day)), last_day && t('until {0}', formatDay(last_day))].filter(Boolean).join(' ');
  return [names, time, dates].filter(Boolean).join(', ');
}
