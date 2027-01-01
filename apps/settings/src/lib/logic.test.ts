import { describe, expect, test } from 'vitest';
import { config, rule } from './fixtures';
import * as l from './logic';
import type { Rule } from './types';

describe('browsers', () => {
  test('brand comes from the type, else from the program name', () => {
    expect(l.brandOf({ command: 'C:\\x\\msedge.exe', args: [] })).toBe('edge');
    expect(l.brandOf({ command: 'C:\\x\\launcher.exe', args: [], _browser_type: 'opera' })).toBe('opera');
    expect(l.brandOf({ command: 'C:\\x\\other.exe', args: [] })).toBeNull();
  });

  test('labels prefer the display name', () => {
    expect(l.labelOf(config(), 'b_two')).toBe('B Two');
    const named = config({ browsers: { a: { command: '', args: [], display_name: 'Work' } } });
    expect(l.labelOf(named, 'a')).toBe('Work');
  });

  test('removing a browser leaves no reference to it and keeps the input', () => {
    const before = config();
    const after = l.removeBrowser(before, 'a', 'b_two');
    expect(Object.keys(after.browsers)).toEqual(['b_two']);
    expect(after.default_browser).toBe('b_two');
    expect(after.rules.map((r) => r.browser)).toEqual(['b_two', 'b_two']);
    expect(after.popup_items).toEqual([{ browser: 'b_two', shortcut: 'b' }]);
    expect(before).toEqual(config());
  });

  test('usage counts what a removal would affect', () => {
    expect(l.usageOf(config(), 'a')).toEqual({ defaultIn: ['Home'], usedIn: ['Home'], rules: 1 });
  });

  test('a detected profile that exists under another name is not new', () => {
    const same = { key: 'chrome_default', browser: { command: 'c:\\chrome\\CHROME.exe', args: ['--profile-directory=Default'] } };
    const other = { key: 'chrome_2', browser: { command: 'C:\\Chrome\\chrome.exe', args: ['--profile-directory=Profile 2'] } };
    expect(l.newlyDetected(config(), [same, other])).toEqual([other]);
  });

  test('keys are readable and unique', () => {
    expect(l.uniqueKey('My Browser!', {})).toBe('my_browser');
    expect(l.uniqueKey('a', { a: 1, a_2: 1 })).toBe('a_3');
    expect(l.uniqueKey('***', {})).toBe('browser');
  });
});

describe('popup', () => {
  test('moves items and ignores impossible moves', () => {
    expect(l.move(['a', 'b', 'c'], 0, 2)).toEqual(['b', 'c', 'a']);
    expect(l.move(['a', 'b'], 0, 2)).toEqual(['a', 'b']);
    expect(l.move(['a', 'b'], 5, 0)).toEqual(['a', 'b']);
  });

  test('a shortcut belongs to one item only', () => {
    const items = config().popup_items;
    expect(l.withShortcut(items, 0, 'B').map((i) => i.shortcut)).toEqual(['B', '']);
    expect(l.withShortcut(items, 0, '').map((i) => i.shortcut)).toEqual(['', 'b']);
    expect(l.nextShortcut(items)).toBe('2');
  });
});

describe('rules', () => {
  test('describes the source and the link separately', () => {
    expect(l.describeRule(rule({ type: 'app', match: 'x.exe' }))).toEqual({ app: 'x.exe', link: '' });
    expect(l.describeRule(rule({ type: 'app+domain', app: 'x.exe', domain: 'a.com' }))).toEqual({ app: 'x.exe', link: 'a.com' });
    expect(l.describeRule(rule({ type: 'regex', match: 'z' }))).toEqual({ app: '', link: 'z' });
  });

  test('cleaning keeps only the fields of the current type and unknown ones', () => {
    const full = { ...rule({ match: ' a.com ', app: 'x.exe', domain: 'b.com', protocol: 'steam://' }), note: 'mine' };
    expect(l.cleanRule(full)).toEqual({ id: 'r', enabled: true, type: 'domain', browser: 'a', match: 'a.com', app: 'x.exe', note: 'mine' });
    expect(l.cleanRule({ ...full, type: 'app' })).not.toHaveProperty('app');
    expect(l.cleanRule({ ...full, type: 'app+domain' })).not.toHaveProperty('match');
    expect(l.cleanRule({ ...full, type: 'protocol' })).toMatchObject({ browser: '', protocol: 'steam://' });
  });
});

describe('apps', () => {
  const steam = { name: 'Steam', sites: ['steam.test'], link: 'steam:{url}', always: false };
  const withApp = config({ apps: { steam }, rules: [rule({ browser: '', open_app: 'steam' }), rule({ browser: '', ask: true })] });

  test('a destination survives the select in both directions', () => {
    for (const value of ['ask', 'app:steam', 'browser:b_two']) {
      expect(l.destinationOf(l.withDestination(rule({ ask: true, open_app: 'x' }), value))).toBe(value);
    }
    expect(l.withDestination(rule({ ask: true }), 'browser:a')).not.toHaveProperty('ask');
  });

  test('cleaning keeps one destination', () => {
    expect(l.cleanRule(rule({ match: 'x', ask: true, open_app: 'steam' }))).toEqual({ id: 'r', enabled: true, type: 'domain', browser: '', match: 'x', ask: true });
    expect(l.cleanRule(rule({ match: 'x', open_app: 'steam' }))).toMatchObject({ browser: '', open_app: 'steam' });
    expect(l.cleanRule(rule({ type: 'protocol', match: 'x', protocol: 'a:', ask: true }))).not.toHaveProperty('ask');
  });

  test('removing an app sends its rules to the default browser', () => {
    const after = l.removeApp(withApp, 'steam');
    expect(after.apps).toEqual({});
    expect(after.rules.map(l.destinationOf)).toEqual(['browser:a', 'ask']);
  });

  test('missing destinations are explained', () => {
    const [toApp, toPopup] = withApp.rules as [Rule, Rule];
    expect(l.destinationProblem(withApp, toApp)).toBe('');
    expect(l.destinationProblem(config(), toApp)).toContain('app was removed');
    const at = (match: string) => l.destinationProblem(withApp, { ...toApp, match });
    for (const fine of ['steam.test', 'shop.steam.test', 'test']) expect(at(fine)).toBe('');
    for (const wrong of ['notsteam.test', 'other.test']) expect(at(wrong)).toContain('Steam is not set up');
    expect(l.destinationProblem(withApp, toPopup)).toBe('');
    expect(l.destinationProblem(withApp, toPopup, null, false)).toContain('popup is off');
    expect(l.destinationProblem(withApp, rule({ browser: 'gone' }))).toContain('browser was removed');
  });

  test('sites and fields are tidied', () => {
    expect(l.parseSites('https://a.com/\n b.com/x, a.com')).toEqual(['a.com', 'b.com/x']);
    const both = { ...steam, name: ' S ', command: ' "C:\\s.exe" ', args: [' -x ', ''] };
    expect(l.cleanApp(both, true)).toEqual({ name: 'S', sites: ['steam.test'], always: false, command: 'C:\\s.exe', args: ['-x'] });
    expect(l.cleanApp(both, false)).toEqual({ name: 'S', sites: ['steam.test'], always: false, link: 'steam:{url}' });
  });

  test('history targets are named', () => {
    expect(l.targetLabel(withApp, 'steam')).toBe('Steam');
    expect(l.targetLabel(withApp, 'b_two')).toBe('B Two');
    expect(l.targetLabel(withApp, 'steam://openurl/')).toBe('steam://openurl/');
  });

  test('only apps that are not in the list are new', () => {
    const found = [{ key: 'steam', app: steam }, { key: 'figma', app: steam }];
    expect(l.newApps(withApp, found).map((d) => d.key)).toEqual(['figma']);
  });

  test('a web app is only new if none starts the same way', () => {
    const web = (profile: string) => ({
      name: 'Video', sites: [], always: false, command: 'C:\\Chrome\\chrome.exe', args: [`--profile-directory=${profile}`, '--app-id=x'],
    });
    const own = config({ apps: { mine: { ...web('Work'), name: 'Renamed' } } });
    const found = [{ key: 'a', app: web('Work') }, { key: 'b', app: web('Home') }];
    expect(l.newApps(own, found).map((d) => d.key)).toEqual(['b']);
  });
});

describe('text', () => {
  test('fuzzy search prefers whole matches', () => {
    expect(l.fuzzy('his', 'History')).toBeGreaterThan(l.fuzzy('hty', 'History') ?? 0);
    expect(l.fuzzy('zz', 'History')).toBeNull();
    expect(l.fuzzy('', 'x')).not.toBeNull();
  });

  test('days are named relative to today, across months and years', () => {
    const now = new Date(2026, 0, 1, 0, 30);
    expect(l.formatDay('2026-01-01', now)).toBe('Today');
    expect(l.formatDay('2025-12-31', now)).toBe('Yesterday');
    expect(l.formatDay('2025-12-30', now)).toContain('2025');
    expect(l.formatDay('2026-01-03', new Date(2026, 0, 9))).not.toContain('2026');
  });

  test('times never contain a date', () => {
    expect(l.formatTime(new Date(2020, 5, 9, 9, 5).getTime() / 1000)).toMatch(/^\D*0?9\D05/);
  });

  test('programs are shown without their file ending', () => {
    expect(l.programName('slack.EXE')).toBe('Slack');
    expect(l.programName('')).toBe('');
  });

  test('links are shown as written', () => {
    expect(l.splitUrl('https://GitHub.com/x?y')).toEqual({ host: 'GitHub.com', rest: '/x?y' });
    expect(l.splitUrl('https://google.com@evil.test/a@b')).toEqual({ host: 'evil.test', rest: '/a@b' });
    expect(l.splitUrl('file:///C:/a.html')).toEqual({ host: '', rest: 'file:///C:/a.html' });
  });

  test('hosts of unreadable links are empty', () => {
    expect(l.hostOf('https://a.com/x')).toBe('a.com');
    expect(l.hostOf('nope')).toBe('');
  });
});

test('says when updates were last checked', () => {
  const now = new Date(2026, 11, 28, 15);
  const at = (day: number) => new Date(2026, 11, day, 9, 5).getTime() / 1000;
  expect(l.formatChecked(0, now)).toBe('Not checked yet');
  expect(l.formatChecked(at(28), now)).toMatch(/^Last checked: today, .*9:05/);
  expect(l.formatChecked(at(27), now)).toMatch(/^Last checked: yesterday/);
});

describe('a second rule for the same links', () => {
  const site = rule({ id: '1', match: 'x.com' });
  const second = (change: Parameters<typeof rule>[0], first = site) => l.duplicateOf([first], rule({ id: '2', match: 'x.com', ...change }))?.id;

  test('is noticed, wherever it opens and however it is written', () => {
    expect([second({}), second({ match: ' X.com ' }), second({ browser: '', ask: true }), second({ type: 'protocol', protocol: 'steam://' })]).toEqual(['1', '1', '1', '1']);
    expect(second({}, { ...site, enabled: false })).toBe('1');
    // The other way round, the new one is for more links.
    expect([second({ match: 'www.x.com' }), second({}, { ...site, match: 'www.x.com' })]).toEqual(['1', undefined]);
    const slack = rule({ id: '1', type: 'app', match: 'Slack.exe' });
    expect(second({ type: 'app', match: 'slack.EXE' }, slack)).toBe('1');
  });
  test('is not itself, and not one for other links', () => {
    expect(l.duplicateOf([site], site)).toBeUndefined();
    expect([second({ match: 'a.x.com' }), second({ type: 'url' }), second({ type: 'app+domain', domain: 'x.com', app: 'a.exe' })]).toEqual([undefined, undefined, undefined]);
    expect(second({ type: 'regex', match: 'A' }, rule({ id: '1', type: 'regex', match: 'a' }))).toBeUndefined();
  });
  test('may be for another space, time or app', () => {
    const schedule = { days: [1], from: '09:00', to: '17:00' };
    expect([second({ spaces: ['w'] }), second({ schedule }), second({ browser: '', open_app: 'steam' })]).toEqual([undefined, undefined, undefined]);
    expect(second({ spaces: ['w', 'v'] }, { ...site, spaces: ['v'] })).toBe('1');
    expect(second({ browser: '', open_app: 'steam' }, rule({ id: '1', match: 'x.com', browser: '', open_app: 'steam' }))).toBe('1');
  });
});

describe('the rule that opened a link', () => {
  const rules = [rule({ id: '1', match: 'x.com' }), rule({ id: '2', type: 'app+domain', domain: 'a.com', app: 'Slack.exe' })];

  const used = (reason: string, id = '', all = rules) => l.usedRule(all, { reason, rule: id });

  test('is found by its id, wherever it is now and whatever it says', () => {
    expect(used('Rule #7: Slack.exe a.com', '2')).toEqual({ label: 'Slack · a.com', id: '2' });
    expect(used('Rule #2: old.com', '1')).toEqual({ label: 'x.com', before: 'old.com', id: '1' });
  });
  test('is not taken for another one that says the same', () => {
    expect(used('Rule #1: x.com', 'gone')).toEqual({ label: 'x.com' });
  });
  test('is found by what it says in older entries', () => {
    expect(used('Rule #7: Slack.exe a.com')).toEqual({ label: 'Slack · a.com', id: '2' });
    const twins = [rule({ id: 'app', match: 'x.com' }), rule({ id: 'browser', match: 'x.com' })];
    expect(used('Rule #2: x.com', '', twins)?.id).toBe('browser');
    expect(used('Rule #7: gone.com')).toEqual({ label: 'gone.com' });
    expect(used('Rule #1')).toEqual({ label: '' });
  });
  test('is none for other reasons', () => {
    for (const reason of ['Default', 'Popup', 'Paused', '', 'Rule Match']) expect(used(reason)).toBeNull();
  });
});

test('rules are compared without regard to the order of their fields', () => {
  const a: Rule = { id: '1', enabled: true, type: 'domain', match: 'x.com', browser: 'a' };
  expect(l.isSameRule(a, { browser: 'a', match: 'x.com', type: 'domain', enabled: true, id: '1' })).toBe(true);
  expect(l.isSameRule(a, { ...a, enabled: false })).toBe(false);
});

describe('private rules', () => {
  const secret = rule({ match: 's.test', private: true });

  test('say when nothing would open', () => {
    expect(l.destinationProblem(config(), secret, ['a'])).toBe('');
    expect(l.destinationProblem(config(), secret, null)).toBe('');
    expect(l.destinationProblem(config(), secret, [])).toContain('cannot open private windows');
    expect(l.destinationProblem(config(), { ...secret, browser: 'gone' }, ['a'])).toContain('do not open');
  });

  test('only a browser stays private', () => {
    expect(l.cleanRule(secret).private).toBe(true);
    expect(l.cleanRule({ ...secret, ask: true })).not.toHaveProperty('private');
    expect(l.cleanRule({ ...secret, open_app: 'steam' })).not.toHaveProperty('private');
    expect(l.cleanRule({ ...secret, private: false })).not.toHaveProperty('private');
  });
});

test('a rule keeps its spaces, and none means all', () => {
  expect(l.cleanRule(rule({ match: 'x', spaces: ['w'] })).spaces).toEqual(['w']);
  expect(l.cleanRule(rule({ match: 'x', spaces: [] }))).not.toHaveProperty('spaces');
});

test('removing a browser also replaces it in spaces', () => {
  const own = config({ spaces: [{ id: 'w', name: 'Work', icon: '', color: '', default_browser: 'b_two', popup_items: [{ browser: 'b_two', shortcut: '1' }] }] });
  expect(l.usageOf(own, 'b_two')).toMatchObject({ defaultIn: ['Work'], usedIn: ['Home', 'Work'] });
  // What takes over is used from then on.
  const unused = { ...own, spaces: [{ ...own.spaces[0]!, unused_browsers: ['a', 'b_two'] }] };
  expect(l.removeBrowser(unused, 'b_two', 'a').spaces[0]?.unused_browsers).toEqual([]);
  expect(l.removeBrowser(own, 'b_two', 'a').spaces[0]).toMatchObject({ default_browser: 'a', popup_items: [] });
});

test('a block for all spaces that is higher up is named', () => {
  const block = rule({ id: 'b', match: 'x.com', block: true });
  const own = rule({ id: 'o', match: 'shop.x.com', spaces: ['w'] });
  const find = (rules: Rule[], wanted = own) => l.blockerOf(config({ rules }), wanted)?.id;
  expect(find([block, own])).toBe('b');
  expect(find([own, block])).toBeUndefined();
  expect(find([{ ...block, enabled: false }, own])).toBeUndefined();
  expect(find([{ ...block, spaces: ['w'] }, own])).toBeUndefined();
  expect(find([{ ...block, match: 'op.x.com' }, own])).toBeUndefined();
  // Without a space the place in the list says it all.
  const shared = rule({ id: 'o', match: 'x.com' });
  expect(find([block, shared], shared)).toBeUndefined();
});

test('a suggestion becomes a rule', () => {
  const base = { id: 'x', site: '', app: '', browser: '', open_app: '', count: 3, total: 3 };
  expect(l.suggestedRule({ ...base, site: 'figma.com', browser: 'a' })).toMatchObject({ type: 'domain', match: 'figma.com', browser: 'a', enabled: true });
  expect(l.suggestedRule({ ...base, app: 'Slack.exe', browser: 'a' })).toMatchObject({ type: 'app', match: 'Slack.exe' });
  expect(l.suggestedRule({ ...base, site: 'f.com', open_app: 'figma' })).toMatchObject({ browser: '', open_app: 'figma' });
});

test('a rule that blocks leads nowhere and keeps nothing else', () => {
  const blocked = l.withDestination(rule({ match: 'x.com', ask: true, private: true }), 'block');
  expect(l.destinationOf(blocked)).toBe('block');
  expect(l.destinationProblem(config(), blocked)).toBe('');
  const { id: _id, ...clean } = l.cleanRule(blocked);
  expect(clean).toEqual({ enabled: true, type: 'domain', match: 'x.com', browser: '', block: true });
  // And back again.
  expect(l.withDestination(blocked, 'browser:a')).not.toHaveProperty('block');
  expect(l.withDestination(blocked, 'ask')).not.toHaveProperty('block');
});
