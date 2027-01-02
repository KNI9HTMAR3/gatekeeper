import { describe, expect, test } from 'vitest';
import { config, rule } from './fixtures';
import { needsSetup, withAnswers } from './setup';
import { type Choice, merge, programsIn, visible } from './transfer';
import type { Config } from './types';

const steam = { name: 'Steam', sites: ['steam.test'], link: 'steam://openurl/{url}', always: false };
const tool = { command: 'C:\\t\\tool.exe', args: ['--a b'], display_name: 'My Tool' };
const found = { browsers: [{ key: 'zen', browser: { command: 'C:\\Zen\\zen.exe', args: [] } }], apps: [{ key: 'steam', app: steam }] };
const all = (theirs: Config): Choice => ({
  programs: programsIn(config(), { config: theirs, missing: [] }, found).map((p) => p.id),
  rules: 'add',
  hasPreferences: false,
});
const nothing: Choice = { programs: [], rules: 'add', hasPreferences: false };

describe('programs in a file', () => {
  const theirs = config({
    browsers: { mine: config().browsers.a!, tool, zen: { command: 'c:\\zen\\ZEN.exe', args: [] }, zen_x: { command: 'C:\\Zen\\zen.exe', args: ['--x'] } },
    apps: { steam, evil: { ...steam, link: 'evil://{url}' }, both: { ...steam, command: 'C:\\x.exe' } },
    rules: [rule({ type: 'protocol', match: 'a.test', protocol: 'steam://openurl/' }), rule({ type: 'protocol', match: 'b.test', protocol: 'odd:' }), rule({ protocol: 'ignored:' })],
  });

  test('only what this computer has as well is trusted', () => {
    const programs = programsIn(config(), { config: theirs, missing: ['browser:tool'] }, found);
    expect(programs.map((p) => [p.id, p.isTrusted, p.isMissing])).toEqual([
      ['browser:tool', false, true],
      ['browser:zen', true, false],
      ['browser:zen_x', false, false],
      ['app:steam', true, false],
      ['app:evil', false, false],
      ['app:both', false, false],
      ['address:steam://openurl/', true, false],
      ['address:odd:', false, false],
    ]);
    expect(programs[0]).toMatchObject({ name: 'My Tool', detail: 'C:\\t\\tool.exe "--a b"' });
    expect(programs[5]?.detail).toBe('C:\\x.exe\nOffered for: steam.test');
  });

  test('an app that takes more links than usual is not trusted', () => {
    const own = config();
    const trusted = (app: object) => programsIn(own, { config: config({ apps: { x: { ...steam, ...app } } }), missing: [] }, found)[0];
    expect(trusted({})?.isTrusted).toBe(true);
    expect(trusted({ always: true })?.isTrusted).toBe(false);
    expect(trusted({ sites: ['com'] })).toMatchObject({ isTrusted: false, detail: 'steam://openurl/{url}\nOffered for: com' });
  });

  test('nearly the same address or browser type is not trusted', () => {
    const theirs = config({ browsers: { z: { command: 'C:\\Zen\\zen.exe', args: [], _browser_type: 'opera' } }, rules: [rule({ type: 'protocol', match: 'a.test', protocol: 'steam:' })] });
    expect(programsIn(config(), { config: theirs, missing: [] }, found).map((p) => p.isTrusted)).toEqual([false, false]);
  });

  test('disguised text is written out', () => {
    expect(visible('a\u3164\u2800\u00a0b \u00fc')).toBe('a\\u{3164}\\u{2800}\\u{a0}b \u00fc');
    expect(visible('a\u202eexe.txt\n')).toBe('a\\u{202e}exe.txt\\u{a}');
  });

  test('an own app is not replaced by one that opens something else', () => {
    const own = config({ apps: { steam } });
    const other = config({ apps: { steam: { ...steam, link: 'evil://{url}' } }, rules: [rule({ browser: '', open_app: 'steam', match: 'e.test' })] });
    expect(programsIn(own, { config: other, missing: [] }, found).map((p) => p.id)).toEqual(['app:steam']);
    expect(merge(own, other, nothing)).toMatchObject({ apps: 0, rules: 0, leftOut: 1 });
    const merged = merge(own, other, { ...nothing, programs: ['app:steam'] });
    expect(Object.keys(merged.config.apps)).toEqual(['steam', 'steam_2']);
    expect(merged.config.rules.at(-1)?.open_app).toBe('steam_2');
  });
});

describe('merging', () => {
  test('importing the own settings changes nothing', () => {
    const own = config({ apps: { steam } });
    const merged = merge(own, own, { ...nothing, hasPreferences: true });
    expect(merged.config).toEqual(own);
    expect(merged).toMatchObject({ browsers: 0, apps: 0, rules: 0, leftOut: 0 });
  });

  test('entries that run the same command stay apart', () => {
    const own = config({ browsers: { a: tool, b_two: tool } });
    expect(merge(own, own, { ...nothing, hasPreferences: true }).config).toEqual(own);
  });

  test('rules follow their browser to its name here', () => {
    const theirs = config({
      browsers: { work: config().browsers.b_two!, a: tool },
      rules: [rule({ match: 'w.test', browser: 'work' }), rule({ match: 't.test', browser: 'a' }), rule({ match: 'gone.test', browser: 'gone' }), rule({ match: 'ask.test', browser: '', ask: true }), rule({ match: 'block.test', browser: '', block: true })],
    });
    expect(merge(config(), theirs, nothing)).toMatchObject({ rules: 3, leftOut: 2 });
    const { config: c, leftOut } = merge(config(), theirs, all(theirs));
    expect(leftOut).toBe(1);
    expect(c.browsers.my_tool).toEqual(tool);
    expect(c.browsers.a).toEqual(config().browsers.a);
    expect(c.rules.slice(2).map((r) => r.browser)).toEqual(['b_two', 'my_tool', '', '']);
    expect(new Set(c.rules.map((r) => r.id)).size).toBe(c.rules.length);
  });

  test('the same browser elsewhere on the disk is the one here', () => {
    const theirs = config({ browsers: { a: { command: 'D:\\chrome.exe', args: ['--profile-directory=default'] } }, rules: [rule({ match: 'n.test' })] });
    expect(programsIn(config(), { config: theirs, missing: [] }, found)).toEqual([]);
    expect(merge(config(), theirs, nothing).config.rules.at(-1)?.browser).toBe('a');
  });

  test('another profile under the same name is another browser', () => {
    const work = { command: 'C:\\Chrome\\chrome.exe', args: ['--profile-directory=Work'] };
    const theirs = config({ browsers: { a: work }, rules: [rule({ match: 'w.test' })] });
    expect(merge(config(), theirs, nothing)).toMatchObject({ rules: 0, leftOut: 1 });
    expect(merge(config(), theirs, all(theirs)).config.browsers.a_2).toEqual(work);
  });

  test('importing twice adds nothing the second time', () => {
    const theirs = config({ browsers: { a: tool }, apps: { steam: { ...steam, link: 'other://{url}' } }, rules: [rule({ match: 'n.test' }), rule({ match: 's.test', browser: '', open_app: 'steam' })] });
    const once = merge(config({ apps: { steam } }), theirs, { ...nothing, programs: ['browser:a', 'app:steam'] });
    expect(once).toMatchObject({ browsers: 1, apps: 1, rules: 2 });
    expect(merge(once.config, theirs, nothing).config).toEqual(once.config);
  });

  test('own sites of an app are kept, and that is said', () => {
    const own = config({ apps: { steam } });
    const theirs = config({ apps: { steam: { ...steam, sites: ['com'], always: true } } });
    const merged = merge(own, theirs, nothing);
    expect(merged.config.apps).toEqual(own.apps);
    expect(merged.keptApps).toEqual(['Steam']);
  });

  test('a program with an unusable key is still added', () => {
    const theirs = config({ browsers: JSON.parse(`{"__proto__":${JSON.stringify(tool)}}`) });
    expect(merge(config(), theirs, all(theirs)).config.browsers.my_tool).toEqual(tool);
  });

  test('own rules come first, are replaced or stay alone', () => {
    const theirs = config({ rules: [rule({ id: 'z', match: 'x.com' }), rule({ match: 'new.test' })] });
    const matches = (rules: Choice['rules']) => merge(config(), theirs, { ...nothing, rules }).config.rules.map((r) => r.match);
    expect(matches('add')).toEqual(['x.com', undefined, 'new.test']);
    expect(matches('replace')).toEqual(['x.com', 'new.test']);
    expect(matches('skip')).toEqual(['x.com', undefined]);
  });

  test('preferences leave out what belongs to this computer', () => {
    const theirs = config({
      browsers: { tool, edge: config().browsers.b_two! }, theme: 'light', paused: true, default_browser: 'tool',
      history: { enabled: false, max_entries: 1 }, popup_items: [{ browser: 'tool', shortcut: 'T' }, { browser: 'edge', shortcut: 'E' }], rules: [],
    });
    const c = merge(config(), theirs, { ...nothing, hasPreferences: true }).config;
    expect(c).toMatchObject({ theme: 'light', paused: false, default_browser: 'a', history: config().history, popup_items: [{ browser: 'b_two', shortcut: 'E' }] });
    expect(merge(config(), theirs, { ...all(theirs), hasPreferences: true }).config.default_browser).toBe('tool');
    expect(merge(config(), theirs, all(theirs)).config.theme).toBe('dark');
  });

  test('names that objects already have are nothing special', () => {
    const theirs = config({ browsers: { constructor: tool }, rules: [rule({ match: 'c.test', browser: 'constructor' })] });
    const c = merge(config(), theirs, all(theirs)).config;
    expect(Object.hasOwn(c.browsers, 'constructor')).toBe(true);
    expect(c.rules.at(-1)?.browser).toBe('constructor');
  });
});

test('setup puts the favourite first and fits the popup', () => {
  const empty = config({ browsers: {}, rules: [], popup_items: [], default_browser: '' });
  const picked = Array.from({ length: 12 }, (_, i) => ({ key: `b${i}`, browser: tool }));
  const c = withAnswers(empty, { picked, favourite: 'b3', modifier: 'Alt', isAlwaysAsking: true, home: { name: ' Work ', icon: 'work', color: 'blue' }, others: [{ name: 'Gaming', icon: 'game', color: 'blue' }] });
  expect(c.home).toEqual({ id: 'home', name: 'Work', icon: 'work', color: 'blue' });
  // Each has a colour of its own, and the first one is on.
  expect(c).toMatchObject({ space: '', picked_at: 0, spaces: [{ name: 'Gaming', color: 'green', default_browser: 'b3', popup_keybind: 'Alt' }] });
  expect(c).toMatchObject({ default_browser: 'b3', popup_keybind: 'Alt', default_click_action: 'popup_only' });
  expect(Object.keys(c.browsers)).toHaveLength(12);
  expect(c.popup_items.map((i) => i.shortcut).join('')).toBe('123456789');
  expect(c.popup_items[0]?.browser).toBe('b3');
});

test('setup is for a first start only', () => {
  const state = { stamp: '0', recovered: null, autostart: false, registered: false, is_default: false, is_taskbar_light: false, version: '', page: null, rule: null, update: { checked_at: 0, version: null, notes: '', can_install: false } };
  const empty = config({ browsers: {}, rules: [] });
  expect(needsSetup({ ...state, config: empty })).toBe(true);
  expect(needsSetup({ ...state, config: empty, recovered: 'config.broken' })).toBe(false);
  expect(needsSetup({ ...state, config: config() })).toBe(false);
});

describe('spaces', () => {
  const look = { icon: 'work', color: 'blue' };
  const work = { id: 'w', name: 'Work', ...look, default_browser: 'x', popup_items: [{ browser: 'x', shortcut: '1' }, { browser: 'gone', shortcut: '2' }], schedule: { days: [1], from: '09:00', to: '17:00' } };
  const unused = { id: 'u', name: 'Unused', ...look };
  const browsers = { x: config().browsers.b_two! };
  const theirs = config({ browsers, spaces: [work, unused], space: 'w', rules: [rule({ match: 'w.test', browser: 'x', spaces: ['w', 'home'], private: true })] });

  test('those a rule needs come along with it', () => {
    const { config: next, spaces } = merge(config(), theirs, nothing);
    expect(spaces).toBe(1);
    // Without the preferences it must not change where other links go.
    expect(next.spaces).toEqual([{ id: next.spaces[0]?.id, name: 'Work', ...look }]);
    expect(next.rules.at(-1)).toMatchObject({ browser: 'b_two', private: true, spaces: [next.spaces[0]?.id, 'home'] });
    expect(next.space).toBe('');
    const all = merge(config(), theirs, { ...nothing, hasPreferences: true });
    expect(all.spaces).toBe(2);
    expect(all.config.spaces[0]).toMatchObject({ default_browser: 'b_two', popup_items: [{ browser: 'b_two', shortcut: '1' }], schedule: work.schedule });
    expect(merge(config(), theirs, { ...nothing, rules: 'skip' }).spaces).toBe(0);
  });

  test('what is not used comes along, under the names here', () => {
    const more = config({ browsers: { ...browsers, y: { command: 'D:\\chrome.exe', args: ['--profile-directory=Default'] } }, unused_browsers: ['x', 'gone'], unused_apps: ['gone'], default_browser: 'y',
      spaces: [{ ...work, unused_browsers: ['y'], always_apps: ['gone'], popup_enabled: false }] });
    const c = merge(config({ unused_apps: ['mine'] }), more, { ...nothing, hasPreferences: true }).config;
    expect(c).toMatchObject({ unused_browsers: ['b_two'], unused_apps: ['mine'] });
    expect(c.spaces[0]).toMatchObject({ unused_browsers: [], always_apps: [], popup_enabled: false });
  });

  test('new programs are for one of the spaces here', () => {
    const own = config({ spaces: [{ id: 'mine', name: 'Mine', ...look }], space: 'mine' });
    const more = config({ browsers: { tool }, rules: [] });
    const c = merge(own, more, all(more)).config;
    expect([c.unused_browsers, c.spaces[0]?.unused_browsers]).toEqual([['tool'], undefined]);
    const preferred = merge(own, more, { ...all(more), hasPreferences: true }).config;
    expect([preferred.unused_browsers, preferred.spaces[0]?.unused_browsers]).toEqual([[], ['tool']]);
  });

  test('one of the same name is used, and importing twice adds nothing', () => {
    const once = merge(config({ spaces: [{ id: 'mine', name: 'work', ...look }] }), theirs, nothing).config;
    expect(once.spaces).toHaveLength(1);
    expect(once.rules.at(-1)?.spaces).toEqual(['mine', 'home']);
    expect(merge(once, theirs, nothing)).toMatchObject({ rules: 0, spaces: 0 });
  });

  test('an own export changes nothing', () => {
    const own = config({ spaces: [{ id: 'mine', name: 'Mine', ...look }] });
    expect(merge(own, own, { ...nothing, hasPreferences: true }).config).toEqual(own);
  });

  test('no more come along than there is room for', () => {
    const own = config({ spaces: Array.from({ length: 5 }, (_, i) => ({ id: `s${i}`, name: `Mine${i}`, ...look })) });
    const needsBoth = { ...theirs, rules: [rule({ match: 'w.test', browser: 'x', spaces: ['u'] })] };
    const merged = merge(own, needsBoth, { ...nothing, hasPreferences: true });
    expect(merged).toMatchObject({ spaces: 1, leftOutSpaces: 1 });
    expect(merged.config.rules.at(-1)).toMatchObject({ enabled: false });
  });

  test('a rule for an unknown space is turned off', () => {
    const odd = config({ browsers, rules: [rule({ match: 'o.test', browser: 'x', spaces: ['gone'] })] });
    const added = merge(config(), odd, nothing).config.rules.at(-1);
    expect(added).toMatchObject({ enabled: false });
    expect(added?.spaces).toBeUndefined();
  });
});
