import { describe, expect, test } from 'vitest';
import { config, rule } from './fixtures';
import { minutesOf } from './schedule';
import * as s from './spaces';
import type { Config, Space } from './types';

/** An hour on a day of the week that begins on Monday, 2026-12-28. */
const at = (day: number, hour: number) => new Date(2026, 11, 27 + day, hour);
const space = (id: string, more: Partial<Space> = {}): Space => ({ id, name: id, icon: 'star', color: 'blue', ...more });
const work = space('work', { schedule: { days: [1], from: '09:00', to: '17:00' } });
const late = space('late', { schedule: { days: [1], from: '12:00', to: '20:00' } });
const both = (picked = '', since: Date | null = null) => config({ spaces: [work, late], space: picked, picked_at: since ? minutesOf(since) : 0 });
const onAt = (c: Config, now: Date) => s.activeSpace(c, now).id;

// The same cases as in `spaces.rs`.
test.each([
  ['', null, at(1, 13), 'work'],
  ['', null, at(1, 18), 'late'],
  ['', null, at(2, 13), s.HOME],
  ['late', at(1, 13), at(1, 16), 'late'],
  [s.HOME, at(1, 13), at(1, 16), s.HOME],
  [s.HOME, at(1, 13), at(1, 17), 'late'],
  [s.HOME, at(1, 9), at(1, 11), s.HOME],
  [s.HOME, at(1, 9), at(1, 12), 'work'],
  ['late', at(1, 21), at(7, 23), 'late'],
  ['late', at(1, 21), at(8, 9), 'work'],
  ['late', null, at(2, 13), s.HOME],
  ['late', at(9, 13), at(2, 13), s.HOME],
  ['deleted', at(1, 13), at(1, 13), 'work'],
])('%j picked at %s is on at %s', (picked, since, now, expected) => {
  expect(onAt(both(picked, since), now)).toBe(expected);
});

test('a pick stays while there are no schedules', () => {
  expect(onAt(config({ spaces: [space('x')], space: 'x' }), at(1, 13))).toBe('x');
});

test('picking what is on by time is not a pick', () => {
  expect(s.picking(both(), 'work', at(1, 13))).toEqual({ space: '', picked_at: 0 });
  const c = { ...both(), ...s.picking(both(), 'late', at(1, 13)) };
  expect([onAt(c, at(1, 13)), onAt(c, at(1, 17)), onAt(c, at(2, 1))]).toEqual(['late', 'late', s.HOME]);
});

describe('settings', () => {
  const apps = { x: { name: 'X', sites: [], always: true }, y: { name: 'Y', sites: [], always: false } };

  test('a change in one space leaves the others alone', () => {
    const before = { ...both(), apps };
    const own = s.withOwn(before, 'work', { default_browser: 'b_two', popup_items: [], always_apps: ['y'] });
    expect(s.settingsIn(own, own.spaces[0]!)).toMatchObject({ default_browser: 'b_two', popup_items: [], default_click_action: 'rules', always_apps: ['y'] });
    expect([own.default_browser, own.apps, own.spaces[1]]).toEqual(['a', apps, late]);
    // The first one has its settings in the config itself.
    const home = s.withOwn(before, s.HOME, { default_browser: 'b_two', popup_enabled: false, always_apps: ['y'] });
    expect(home).toMatchObject({ default_browser: 'b_two', popup_enabled: false, apps: { x: { always: false }, y: { always: true } }, spaces: before.spaces });
    expect(home).not.toHaveProperty('always_apps');
    expect(s.settingsIn(home, home.home)).toMatchObject({ popup_enabled: false, always_apps: ['y'] });
    // A browser that is gone counts as none.
    expect(s.settingsIn(before, space('x', { default_browser: 'gone' })).default_browser).toBe('a');
  });

  test('a browser that is not used leaves the popup of that space only', () => {
    const c = s.withoutBrowserIn(both(), 'work', 'b_two');
    expect(s.settingsIn(c, c.spaces[0]!)).toMatchObject({ unused_browsers: ['b_two'], popup_items: [{ browser: 'a' }] });
    expect(s.settingsIn(c, c.home)).toMatchObject({ unused_browsers: [], popup_items: config().popup_items });
    // Links have to open somewhere.
    expect(s.withoutBrowserIn(both(), 'work', 'a')).toEqual(both());
  });

  test('new programs are for the space they are added in', () => {
    const browser = { command: 'n.exe', args: [] };
    const c = s.withApps(s.withBrowsers(both(), 'work', { n: browser }), 'work', apps);
    const unused = (x: Space) => [s.settingsIn(c, x).unused_browsers, s.settingsIn(c, x).unused_apps];
    expect(unused(c.spaces[0]!)).toEqual([[], []]);
    expect(unused(c.home)).toEqual([['n'], ['x', 'y']]);
    expect(unused(c.spaces[1]!)).toEqual([['n'], ['x', 'y']]);
    // The very first browser is needed everywhere.
    const first = s.withBrowsers({ ...both(), browsers: {}, default_browser: '' }, 'work', { n: browser });
    expect(first).toMatchObject({ default_browser: 'n', unused_browsers: [], spaces: [{ default_browser: 'n' }, { default_browser: 'n' }] });
  });
});

describe('rules', () => {
  const rules = [rule({ id: '1' }), rule({ id: '2', spaces: ['work'] }), rule({ id: '3', spaces: ['late'] }), rule({ id: '4', spaces: ['gone'] }), rule({ id: '5', spaces: ['late', 'work'] })];
  const c = { ...both(), rules };
  const ids = (list: { id: string }[]) => list.map((r) => r.id).join('');

  test('those of the space, and those for all', () => {
    const { own, shared } = s.rulesIn(c, 'work');
    expect([ids(own), ids(shared)]).toEqual(['25', '14']);
    expect(ids(s.rulesIn(c, s.HOME).own)).toBe('');
  });

  test('moving some leaves the others where they are', () => {
    const { own } = s.rulesIn(c, 'work');
    expect(ids(s.reordered(rules, own.toReversed()))).toBe('15342');
    // The file may have changed: what is gone stays gone, and newer contents stay.
    const newer = [rule({ id: '5', match: 'new' }), rule({ id: '1' })];
    expect(s.reordered(newer, rules)).toEqual(newer.toReversed());
  });

  test('have the number they have on the page of a space', () => {
    const c = { ...config({ spaces: [work, late] }), rules: [rule({ id: 'all' }), rule({ id: 'work', spaces: ['work'] }), rule({ id: 'late', spaces: ['late'] })] };
    expect([s.numberOf(c, 'all', ['work']), s.numberOf(c, 'all', [s.HOME])]).toEqual([2, 1]);
    // The page that is open comes first. What it does not list is on another.
    expect([s.numberOf(c, 'all', [s.HOME, 'work']), s.numberOf(c, 'late', [s.HOME, 'late'])]).toEqual([1, 1]);
    expect(s.numberOf(c, 'gone', [s.HOME, 'work'])).toBe(0);
  });

  test('one can only be saved together with what it needs', () => {
    const saved = config();
    const draft = { ...both(), browsers: { ...saved.browsers, n: { command: 'n', args: [] } } };
    const needs = (r: Parameters<typeof rule>[0]) => s.needsUnsaved(rule(r), draft, saved);
    expect([needs({ browser: 'n' }), needs({ spaces: ['work'] })]).toEqual([true, true]);
    // What is missing anyway is nothing to wait for.
    expect([needs({}), needs({ browser: 'gone' }), needs({ browser: '', ask: true, spaces: [s.HOME, 'gone'] })]).toEqual([false, false, false]);
  });

  test('a new one is for the space it is made in, if there are several', () => {
    expect(s.spacesOfNew(c, s.HOME)).toEqual({ spaces: [s.HOME] });
    expect(s.spacesOfNew(config(), s.HOME)).toEqual({});
  });
});

test('the history knows a space by id', () => {
  const c = config({ spaces: [space('w', { name: 'Work' })] });
  const names = ['w', 'Work', '', 'home', 'Gone'].map((noted) => s.spaceOfEntry(c, noted)?.name);
  expect(names).toEqual(['Work', undefined, 'Home', 'Home', undefined]);
});

describe('changing the spaces themselves', () => {
  const now = at(1, 13);

  test('a new one starts like another and is on', () => {
    const from = { ...work, popup_items: [], unused_apps: ['x'] };
    const c = s.addSpace(config({ spaces: [from] }), { id: 'new', name: 'New', icon: 'game', color: 'red' }, from, now);
    expect(c.spaces[1]).toMatchObject({ id: 'new', name: 'New', popup_items: [], unused_apps: ['x'], popup_enabled: true });
    expect(c.spaces[1]).not.toHaveProperty('schedule');
    expect(onAt(c, now)).toBe('new');
  });

  test('an edit does not lead to another space', () => {
    const c = both('late', at(1, 13));
    const evening = { days: [1], from: '19:00', to: '20:00' };
    for (const next of [s.editSpace(c, 'late', { schedule: evening }, now), s.editSpace(c, 'late', { schedule: undefined }, now), s.moveSpace(c, 'late', 0, now), s.removeSpace(c, 'work', now)]) {
      expect(onAt(next, now)).toBe('late');
    }
    expect(s.editSpace(c, 'late', { schedule: undefined }, now).spaces[1]).not.toHaveProperty('schedule');
    // One without a schedule can be on for days before it gets one.
    const old = config({ spaces: [space('x')], space: 'x', picked_at: minutesOf(at(-9, 1)) });
    expect(onAt(s.editSpace(old, 'x', { schedule: work.schedule }, at(2, 13)), at(2, 13))).toBe('x');
    expect(s.editSpace(c, s.HOME, { name: 'Me' }, now)).toEqual({ ...c, home: { ...c.home, name: 'Me' } });
  });
});

test('removing a space never makes its rules apply always', () => {
  const rules = [rule({ spaces: ['work'] }), rule({ spaces: ['work', 'late'] }), rule({})];
  const next = s.removeSpace({ ...both(), rules }, 'work', at(1, 10));
  expect(next.spaces).toEqual([late]);
  expect(onAt(next, at(1, 10))).toBe(s.HOME);
  expect(next.rules).toEqual([rule({ enabled: false }), rule({ spaces: ['late'] }), rule({})]);
});

test('the next space takes the place of the first', () => {
  const apps = { x: { name: 'X', sites: [], always: false } };
  const heir = { ...work, icon: 'work', default_browser: 'b_two', popup_enabled: false, always_apps: ['x'] };
  const rules = [rule({ spaces: [s.HOME] }), rule({ spaces: ['work', s.HOME] }), rule({ spaces: ['late'] }), rule({})];
  const next = s.removeSpace({ ...config({ spaces: [heir, late], apps, space: s.HOME, picked_at: 9 }), rules }, s.HOME, at(2, 1));
  expect(next).toMatchObject({ home: { id: s.HOME, name: 'work', icon: 'work' }, spaces: [late], default_browser: 'b_two', popup_enabled: false, apps: { x: { always: true } }, space: '', picked_at: 0 });
  expect(next.home).not.toHaveProperty('schedule');
  expect(next.rules).toEqual([rule({ enabled: false }), rule({ spaces: [s.HOME] }), rule({ spaces: ['late'] }), rule({})]);
  // There is always one.
  expect(s.removeSpace(config(), s.HOME, at(2, 1))).toEqual(config());
});

test('there is room for seven', () => {
  const some = (n: number) => config({ spaces: Array.from({ length: n }, (_, i) => space(`s${i}`)) });
  expect([s.isFull(some(5)), s.isFull(some(6))]).toEqual([false, true]);
});

test('looks', () => {
  expect(s.glyphOf('work')).toBe('\uE821');
  expect(s.glyphOf('constructor')).toBe(s.glyphOf('star'));
  expect(s.colorOf('blue', 'light')).toBe('#1d5fc4');
  expect(s.colorOf('toString', 'dark')).toBe(s.colorOf('green', 'dark'));
  expect(s.freeColor(both())).toBe('violet');
  expect(s.freeIcon(both())).toBe('work');
  expect(s.freeIcon(config({ spaces: [space('x', { icon: 'work' })] }))).toBe('game');
});

describe('in words', () => {
  test('problems', () => {
    expect(s.spaceProblem({ ...work, name: ' ' }, [])).toContain('name');
    for (const name of ['PC', 'Workspace12']) expect(s.spaceProblem({ ...work, name }, [])).toContain('3 to 10');
    for (const name of ['My work', 'Work!', 'Fun😀']) expect(s.spaceProblem({ ...work, name }, [])).toContain('only letters');
    for (const name of ['DIY', 'Work2', 'Büro', 'වැඩ', 'ශ්‍රී', 'Workspace1']) expect(s.spaceProblem({ ...work, name }, [])).toBe('');
    expect(s.spaceProblem({ ...work, name: 'LATE' }, [late])).toContain('already');
    expect(s.spaceProblem({ ...work, schedule: { days: [], from: '09:00', to: '17:00' } }, [])).toContain('day');
    expect(s.spaceProblem(work, [late])).toBe('');
  });

  test('names', () => {
    expect(s.either(s.spaceNames(both(), ['work', s.HOME]))).toBe('work or Home');
    expect(s.either(['a', 'b', 'c'])).toBe('a, b or c');
    expect(s.spaceNames(config(), ['gone'])).toEqual(['a deleted space']);
  });
});
