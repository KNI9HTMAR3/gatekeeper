import { describe, expect, test } from 'vitest';
import * as s from './schedule';

/** A day of the week that begins on Monday, 2026-12-28. */
const at = (day: number, time: string) => {
  const [hour = 0, minute = 0] = time.split(':').map(Number);
  return new Date(2026, 11, 27 + day, hour, minute);
};

// The same cases as in `schedule.rs`.
test.each([
  [[1, 2], '09:00', '17:00', at(1, '09:00'), true],
  [[1, 2], '09:00', '17:00', at(2, '16:59'), true],
  [[1, 2], '09:00', '17:00', at(1, '17:00'), false],
  [[1, 2], '09:00', '17:00', at(3, '10:00'), false],
  [[5], '22:00', '02:00', at(5, '23:00'), true],
  [[5], '22:00', '02:00', at(6, '01:59'), true],
  [[5], '22:00', '02:00', at(5, '01:00'), false],
  [[7], '22:00', '02:00', at(1, '01:00'), true],
  [[3], '00:00', '00:00', at(3, '12:00'), true],
  [[3], '00:00', '00:00', at(4, '00:00'), false],
  [[], '00:00', '23:59', at(1, '12:00'), false],
  [[1], '25:00', '26:00', at(1, '12:00'), false],
  [[1], '', '17:00', at(1, '12:00'), false],
])('schedule %j %s-%s at %s', (days, from, to, now, expected) => {
  expect(s.covers({ days, from, to }, now)).toBe(expected);
});

test.each([
  ['2026-12-29', '', at(1, '23:00'), false],
  ['2026-12-29', '', at(2, '23:00'), true],
  ['', '2026-12-29', at(2, '23:30'), true],
  ['', '2026-12-29', at(3, '01:00'), true],
  ['', '2026-12-29', at(3, '23:00'), false],
  ['2026-12-29', '', at(2, '01:00'), false],
  ['2026-12-29', '2026-12-29', at(2, '22:00'), true],
  ['2026-02-30', '', at(2, '23:00'), false],
  ['', 'soon', at(2, '23:00'), false],
  ['2026-1-5', '', at(2, '23:00'), true],
  ['', '2026-2-5', at(2, '23:00'), false],
])('dates %s-%s at %s', (first_day, last_day, now, expected) => {
  expect(s.covers({ days: [1, 2, 3, 4, 5, 6, 7], from: '22:00', to: '02:00', first_day, last_day }, now)).toBe(expected);
});

describe('begins or ends next', () => {
  const every = [1, 2, 3, 4, 5, 6, 7];
  const day = (text: string) => Date.parse(text) / 60_000;
  const next = (schedule: Parameters<typeof s.nextChange>[0], now: Date) => s.nextChange(schedule, s.minutesOf(now));

  // The same cases as in `schedule.rs`.
  test.each([
    [{ days: [1, 2], from: '09:00', to: '17:00' }, at(1, '08:59'), at(1, '09:00')],
    [{ days: [1, 2], from: '09:00', to: '17:00' }, at(1, '09:00'), at(1, '17:00')],
    [{ days: [1, 2], from: '09:00', to: '17:00' }, at(2, '17:00'), at(8, '09:00')],
    [{ days: [5], from: '22:00', to: '02:00' }, at(6, '01:00'), at(6, '02:00')],
    [{ days: [5], from: '22:00', to: '02:00' }, at(6, '02:00'), at(12, '22:00')],
    [{ days: [1, 2], from: '00:00', to: '00:00' }, at(1, '12:00'), at(3, '00:00')],
    [{ days: every, from: '00:00', to: '00:00' }, at(1, '12:00'), null],
    [{ days: [1], from: '', to: '17:00' }, at(1, '12:00'), null],
    [{ days: [], from: '09:00', to: '17:00' }, at(1, '12:00'), null],
  ])('%j after %s', (schedule, now, expected) => expect(next(schedule, now)).toBe(expected && s.minutesOf(expected)));

  test('with dates', () => {
    const until = { days: every, from: '00:00', to: '00:00', first_day: '2027-01-20', last_day: '2027-02-20' };
    expect(next(until, at(1, '12:00'))).toBe(day('2027-01-20'));
    expect(s.nextChange(until, day('2027-01-21'))).toBe(day('2027-02-21'));
    expect(s.nextChange(until, day('2027-02-21'))).toBeNull();
  });
});

describe('in words', () => {
  test.each([
    [{ days: [1, 2, 3, 4, 5], from: '09:00', to: '17:00' }, 'Mon to Fri, 09:00 to 17:00'],
    [{ days: [7, 6], from: '10:00', to: '10:00' }, 'Sat and Sun, all day'],
    [{ days: [3, 1], from: '10:00', to: '12:00', first_day: 'X' }, 'Mon, Wed, 10:00 to 12:00, from X'],
    [{ days: [1], from: '10:00', to: '12:00', first_day: 'X', last_day: 'Y' }, 'Mon, 10:00 to 12:00, from X until Y'],
    [{ days: [1], from: '10:00', to: '12:00', first_day: 'X', last_day: 'X' }, 'Mon, 10:00 to 12:00, only on X'],
  ])('%j', (schedule, text) => expect(s.describeSchedule(schedule, undefined, (d) => d)).toBe(text));

  test('what is wrong', () => {
    const good = { days: [1], from: '09:00', to: '17:00' };
    expect(s.scheduleProblem(good)).toBe('');
    expect(s.scheduleProblem({ ...good, first_day: '2026-12-30', last_day: '2026-12-30' })).toBe('');
    expect(s.scheduleProblem({ ...good, days: [] })).toContain('day');
    expect(s.scheduleProblem({ ...good, from: '' })).toContain('starts');
    expect(s.scheduleProblem({ ...good, last_day: '2027-02-29' })).toContain('valid');
    expect(s.scheduleProblem({ ...good, first_day: '2026-12-31', last_day: '2026-12-30' })).toContain('before');
  });

  test('dates that are not set are left out', () => {
    expect(s.cleanSchedule({ days: [1], from: 'a', to: 'b', first_day: '', last_day: 'z' })).toEqual({ days: [1], from: 'a', to: 'b', last_day: 'z' });
  });
});
