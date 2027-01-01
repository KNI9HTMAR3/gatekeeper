import { describe, expect, test } from 'vitest';
import { rule } from './fixtures';
import { formOf, missingIn, readSite, type RuleForm, ruleOf, suggestApps, suggestSites, toPattern } from './ruleForm';
import type { HistoryRow } from './types';

const form = (f: Partial<RuleForm>): RuleForm => ({ mode: 'site', site: '', isPart: false, app: '', ...f });
const row = (url: string, app = ''): HistoryRow => ({ id: 1, time: 1, url, app, reason: '', rule: '', target: '', space: '' });

test.each([
  ['github.com', 'github.com', ''],
  [' https://www.github.com/KNI9HTMAR3/betterlink/?tab=readme#top ', 'github.com', '/KNI9HTMAR3/betterlink'],
  ['https://user:pw@example.com:8080?x=1', 'example.com', ''],
  ['github.com/company/', 'github.com', '/company'],
  ['www.github.com', 'www.github.com', ''],
  ['https://www.com/', 'www.com', ''],
  ['localhost:3000/a', 'localhost', '/a'],
  ['', '', ''],
])('reads a site from %j', (text, host, path) => {
  expect(readSite(text)).toMatchObject({ host, path });
});

describe('ruleOf', () => {
  const start = rule({ match: 'old.com', app: 'Old.exe', ask: true, browser: '' });

  test('a whole site', () => {
    expect(ruleOf(form({ site: 'https://www.github.com/a' }), start)).toEqual({
      id: 'r', enabled: true, type: 'domain', match: 'github.com', browser: '', ask: true,
    });
  });
  test('a part of a site', () => {
    expect(ruleOf(form({ site: 'github.com/a', isPart: true }), rule({}))).toMatchObject({ type: 'url', match: 'github.com/a', browser: 'a' });
    expect(ruleOf(form({ site: 'github.com', isPart: true }), rule({}))).toMatchObject({ type: 'domain', match: 'github.com' });
  });
  test('a part keeps what its links really start with', () => {
    const part = (site: string) => ruleOf(form({ site, isPart: true }), rule({})).match;
    expect(part('https://www.x.com/company/')).toBe('www.x.com/company');
    expect(part('http://me@localhost:3000/a?b')).toBe('localhost:3000/a');
  });
  test('a site from one app', () => {
    const made = ruleOf(form({ site: 'github.com', app: ' Slack.exe ' }), rule({}));
    expect(made).toMatchObject({ type: 'app+domain', domain: 'github.com', app: 'Slack.exe' });
    expect(made).not.toHaveProperty('match');
  });
  test('an app', () => {
    const made = ruleOf(form({ mode: 'app', app: 'Slack.exe', site: 'left.over' }), start);
    expect(made).toMatchObject({ type: 'app', match: 'Slack.exe' });
    expect(made).not.toHaveProperty('app');
  });
  test('a pattern is left to its own fields', () => {
    const regex = rule({ type: 'regex', match: ' jira-\\d+ ' });
    expect(ruleOf(form({ mode: 'pattern' }), regex)).toMatchObject({ type: 'regex', match: 'jira-\\d+' });
  });
});

test.each([
  rule({ match: 'www.x.com' }),
  rule({ match: 'x.com', app: 'Slack.exe' }),
  rule({ type: 'url', match: 'www.x.com:81/a' }),
  rule({ type: 'app', match: 'Slack.exe' }),
  rule({ type: 'app+domain', domain: 'x.com', app: 'Slack.exe' }),
  rule({ type: 'url', match: 'x.com/a', app: 'Slack.exe' }),
  rule({ type: 'url', match: 'https://x.com/a?b=' }),
  rule({ type: 'glob', match: '*.x.com/*', app: 'Slack.exe' }),
  rule({ type: 'protocol', match: 'x.com', protocol: 'x://', browser: '' }),
])('opening and applying changes nothing: %j', (original) => {
  expect(ruleOf(formOf(original), original)).toEqual(original);
});

test('advanced goes on from the simple form', () => {
  const url = rule({ type: 'url', match: 'x.com/a', app: 'Slack.exe' });
  const edited = form({ site: 'y.com/b', isPart: true });
  expect(toPattern(edited, url)).toEqual(rule({ type: 'url', match: 'y.com/b' }));
  expect(toPattern(form({ site: 'y.com' }), rule({ match: 'y.com' }))).toMatchObject({ type: 'glob', match: '' });
  const glob = rule({ type: 'glob', match: '*.x.com' });
  expect(toPattern(form({ app: 'Code.exe' }), glob)).toMatchObject({ type: 'glob', match: '*.x.com', app: 'Code.exe' });
  expect(toPattern(form({ mode: 'app', app: 'Code.exe' }), glob)).toMatchObject({ match: '*.x.com', app: '' });
});

test('says what is missing', () => {
  expect(missingIn(form({}))).toContain('website');
  expect(missingIn(form({ mode: 'app' }))).toContain('app');
  expect(missingIn(form({ site: 'x.com' }))).toBe('');
  expect(missingIn(form({ mode: 'pattern' }))).toBe('');
});

test('suggests frequent sites without a rule', () => {
  const rows = ['https://a.com/1', 'https://b.com', 'https://www.b.com/2', 'https://x.com', 'not a link:'].map((u) => row(u));
  expect(suggestSites(rows, [rule({ match: 'X.com' })]).slice(0, 2)).toEqual(['b.com', 'a.com']);
  expect(suggestSites(rows, [])).toContain('x.com');
});

test('suggests apps from the history, then open ones, but no browsers', () => {
  const rows = [row('https://a', 'Code.exe'), row('https://a', 'Slack.exe'), row('https://a', 'slack.exe'), row('https://a')];
  const browsers = { c: { command: 'C:\\x\\Chrome.exe', args: [] } };
  expect(suggestApps(rows, ['chrome.exe', 'Discord.exe', 'code.exe'], browsers)).toEqual(['Code.exe', 'Slack.exe', 'Discord.exe']);
});

test('the simple form keeps what else a rule has', () => {
  const whole = rule({ match: 'x.com', private: true, spaces: ['w'], schedule: { days: [1], from: '09:00', to: '17:00' } });
  expect(ruleOf(formOf(whole), whole)).toEqual(whole);
});
