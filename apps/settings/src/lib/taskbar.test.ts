import { expect, test } from 'vitest';
import { HOME } from './spaces';
import { buttonsFor, MAX_BUTTONS, POWER, spaceOf } from './taskbar';
import type { Config, Space } from './types';

const space = (id: string, color = 'blue'): Space => ({ id, name: id.toUpperCase(), icon: 'work', color });
const home = space(HOME, 'green');
const config = (spaces: Space[] = [], paused = false) => ({ home, spaces, paused }) as unknown as Config;

test('only switches Betterlink on and off while there is one space', () => {
  const [power, ...rest] = buttonsFor(config(), home, false);
  expect(rest).toEqual([]);
  expect(power).toMatchObject({ id: POWER, isOn: true });
  expect(power?.tip).toContain('pause');
});

test('says that it is paused', () => {
  const [power] = buttonsFor(config([], true), home, false);
  expect(power?.isOn).toBe(false);
  expect(power?.tip).toContain('turn on');
});

test('has a button for each space and marks the one that is on', () => {
  const work = space('work');
  const all = buttonsFor(config([work]), work, false);
  expect(all.map((b) => [spaceOf(b.id), b.isOn])).toEqual([[null, true], [HOME, false], ['work', true]]);
  expect(all[1]?.color).not.toBe(all[2]?.color);
  expect(buttonsFor(config([work]), work, true)[2]?.color).not.toBe(all[2]?.color);
});

test('always includes the space that is on when there are too many', () => {
  const many = Array.from({ length: 9 }, (_, i) => space(`s${i}`));
  const ids = (on: Space) => buttonsFor(config(many), on, false).map((b) => spaceOf(b.id));
  expect(ids(home)).toHaveLength(MAX_BUTTONS);
  expect(ids(home)[1]).toBe(HOME);
  expect(ids(many[8] as Space).at(-1)).toBe('s8');
});
