import { locale, t } from './i18n';
/** Pure config edits and text helpers. Nothing here mutates its input. */
import { allSpaces, type Own, settingsIn, withOwn } from './spaces';
import type { Browser, Config, Detected, DetectedApp, HistoryRow, LinkApp, PopupItem, Rule, RuleKind, Suggestion } from './types';

const BRANDS = ['chrome', 'edge', 'firefox', 'brave', 'opera', 'vivaldi', 'arc', 'zen'] as const;
export type Brand = (typeof BRANDS)[number];

/** Same result as `prettify` in the core crate. */
export function prettify(key: string): string {
  return key
    .split(/[_\s]+/)
    .filter(Boolean)
    .map((w) => w.charAt(0).toUpperCase() + w.slice(1))
    .join(' ');
}

export function labelOf(config: Config, key: string): string {
  return config.browsers[key]?.display_name || prettify(key);
}

/** Name of whatever opened a link: a browser, an app or, in older entries, an address. */
export function targetLabel(config: Config, target: string): string {
  const isAddress = target.includes(':');
  return (!(target in config.browsers) && config.apps[target]?.name) || (isAddress ? target : labelOf(config, target));
}

/** Older configs have no browser type, so fall back to the program's name. */
export function brandOf(browser: Browser | undefined): Brand | null {
  if (!browser) return null;
  const exe = browser.command.split(/[\\/]/).pop()?.toLowerCase() ?? '';
  const known = BRANDS.find((b) => b === browser._browser_type);
  return known ?? BRANDS.find((b) => exe.replace('msedge', 'edge').startsWith(b)) ?? null;
}

export function profileOf(browser: Browser): string {
  const exe = browser.command.split(/[\\/]/).pop() ?? browser.command;
  return [exe, ...browser.args, ...(browser.container ? ['container'] : [])].join('  ');
}

export function move<T>(items: readonly T[], from: number, to: number): T[] {
  const item = items[from];
  if (item === undefined || to < 0 || to >= items.length) return [...items];
  return items.toSpliced(from, 1).toSpliced(to, 0, item);
}

export function uniqueKey(name: string, taken: Record<string, unknown>): string {
  const base =
    name
      .trim()
      .toLowerCase()
      .replace(/[^\p{L}\p{N}]+/gu, '_')
      .replace(/^_+|_+$/g, '') || 'browser';
  if (!(base in taken)) return base;
  let n = 2;
  while (`${base}_${n}` in taken) n += 1;
  return `${base}_${n}`;
}

export interface Usage {
  /** Names of the spaces that have it as their default, and of those that use it. */
  defaultIn: string[];
  usedIn: string[];
  rules: number;
}

export function usageOf(config: Config, key: string): Usage {
  const namesOf = (isIt: (own: Own) => boolean) => allSpaces(config).filter((s) => isIt(settingsIn(config, s))).map((s) => s.name);
  return {
    defaultIn: namesOf((own) => own.default_browser === key),
    usedIn: namesOf((own) => !own.unused_browsers.includes(key)),
    rules: config.rules.filter((r) => r.type !== 'protocol' && r.browser === key).length,
  };
}

/** Remove a browser from all spaces and point the defaults and rules that used it elsewhere. */
export function removeBrowser(config: Config, key: string, replacement: string): Config {
  const { [key]: _removed, ...browsers } = config.browsers;
  const next = {
    ...config,
    browsers,
    rules: config.rules.map((r) => (r.browser === key ? { ...r, browser: replacement } : r)),
  };
  return allSpaces(config).reduce((c, space) => {
    const own = settingsIn(config, space);
    const isDefault = own.default_browser === key;
    // The default browser is always one that is used.
    const isGone = (k: string) => k === key || (isDefault && k === replacement);
    return withOwn(c, space.id, {
      ...(isDefault ? { default_browser: replacement } : {}),
      popup_items: own.popup_items.filter((i) => i.browser !== key),
      unused_browsers: own.unused_browsers.filter((k) => !isGone(k)),
    });
  }, next);
}

/** Where a rule sends its links, as the value of a select. */
export function destinationOf(rule: Rule): string {
  if (rule.block) return 'block';
  if (rule.ask) return 'ask';
  return rule.open_app ? `app:${rule.open_app}` : `browser:${rule.browser}`;
}

export function withDestination(rule: Rule, value: string): Rule {
  const { open_app: _app, ask: _ask, block: _block, ...rest } = rule;
  if (value === 'block') return { ...rest, browser: '', block: true };
  if (value === 'ask') return { ...rest, browser: '', ask: true };
  const key = value.slice(value.indexOf(':') + 1);
  return value.startsWith('app:') ? { ...rest, browser: '', open_app: key } : { ...rest, browser: key };
}

/** Whether one of two sites lies within the other. */
function isSameSite(a: string, b: string): boolean {
  const [x, y] = [a, b].map((s) => `.${hostOf(`https://${s.trim().replace(/^\*?\.+/, '')}`)}`) as [string, string];
  return x.endsWith(y) || y.endsWith(x);
}

const siteOf = (rule: Rule) => (rule.type === 'domain' ? rule.match : rule.type === 'app+domain' ? rule.domain : undefined)?.trim().toLowerCase();

/**
 * The rule for all spaces that blocks a site before a space's own rule for it
 * can apply, as decided by the core crate: only those higher in the whole list.
 */
export function blockerOf(config: Config, rule: Rule): Rule | undefined {
  const site = siteOf(rule);
  if (!rule.spaces?.length || !site || rule.block) return undefined;
  return config.rules
    .slice(0, config.rules.findIndex((r) => r.id === rule.id))
    .find((r) => r.enabled && r.block && !r.spaces?.length && r.type === 'domain' && `.${site}`.endsWith(`.${siteOf(r)}`));
}

/**
 * What is wrong with where a rule leads, or an empty string. `privates` are the
 * browsers that can open private windows, or null while that is not known.
 * `isPopupOn` is whether the space that is on has a popup.
 */
export function destinationProblem(config: Config, rule: Rule, privates: readonly string[] | null = null, isPopupOn = true): string {
  if (rule.type === 'protocol' || rule.block) return '';
  if (rule.ask) return isPopupOn ? '' : t('The popup is off, so the default browser opens instead');
  if (rule.open_app) {
    const app = config.apps[rule.open_app];
    if (!app) return t('Its app was removed, so the default browser opens instead');
    const site = rule.type === 'domain' ? rule.match : rule.type === 'app+domain' ? rule.domain : undefined;
    return !site || app.sites.some((s) => isSameSite(s, site)) ? '' : t('{0} is not set up for this site. Add it under Apps first', app.name);
  }
  if (rule.private) {
    if (!(rule.browser in config.browsers)) return t('Its browser was removed, so these links do not open');
    const isKnown = privates?.includes(rule.browser) ?? true;
    return isKnown ? '' : t('Betterlink cannot open private windows in {0}, so these links do not open', labelOf(config, rule.browser));
  }
  return rule.browser in config.browsers ? '' : t('Its browser was removed, so the default opens instead');
}

/** Remove an app. Rules that used it go to the default browser. */
export function removeApp(config: Config, key: string): Config {
  const { [key]: _removed, ...apps } = config.apps;
  const rules = config.rules.map((r) =>
    r.open_app === key ? withDestination(r, `browser:${config.default_browser}`) : r,
  );
  const next = { ...config, apps, apps_found: true, rules };
  const without = (keys: readonly string[]) => keys.filter((k) => k !== key);
  return allSpaces(config).reduce((c, space) => {
    const { unused_apps, always_apps } = settingsIn(config, space);
    return withOwn(c, space.id, { unused_apps: without(unused_apps), always_apps: without(always_apps) });
  }, next);
}

/** Sites as people type them, one per line, with or without `https://`. */
export function parseSites(text: string): string[] {
  const sites = text.split(/[\s,]+/).map((s) => s.replace(/^https?:\/\//i, '').replace(/\/+$/, ''));
  return [...new Set(sites.filter(Boolean))];
}

/** Drop what the chosen way of opening does not use, so it cannot linger. */
export function cleanApp(app: LinkApp, isProgram: boolean): LinkApp {
  const { link = '', command = '', args = [], shortcut = '', ...rest } = app;
  const path = command.trim().replace(/^"(.*)"$/, '$1');
  return {
    ...rest,
    name: app.name.trim(),
    ...(isProgram ? { command: path, args: args.map((a) => a.trim()).filter(Boolean) } : { link: link.trim() }),
    ...(shortcut ? { shortcut } : {}),
  };
}

const identity = (b: Browser) => [b.command, ...b.args, b.container ?? ''].join('\n').toLowerCase();

/** Found apps that are not set up yet, even under another name. */
export function newApps(config: Config, found: readonly DetectedApp[]): DetectedApp[] {
  const started = ({ command = '', args = [] }: LinkApp) => command && identity({ command, args });
  const known = new Set(Object.values(config.apps).map(started).filter(Boolean));
  return found.filter((d) => !(d.key in config.apps) && !known.has(started(d.app)));
}

/** Detected browsers that are not set up yet, even under another name. */
export function newlyDetected(config: Config, found: readonly Detected[]): Detected[] {
  const known = new Set(Object.values(config.browsers).map(identity));
  return found.filter((d) => !(d.key in config.browsers) && !known.has(identity(d.browser)));
}

export function nextShortcut(items: readonly PopupItem[]): string {
  const used = new Set(items.map((i) => i.shortcut.toUpperCase()));
  return [...'123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ'].find((c) => !used.has(c)) ?? '';
}

/** Give an item a key, taking it away from any other item. */
export function withShortcut(items: readonly PopupItem[], index: number, key: string): PopupItem[] {
  return items.map((item, i) => {
    if (i === index) return { ...item, shortcut: key };
    const isTaken = key !== '' && item.shortcut.toUpperCase() === key.toUpperCase();
    return isTaken ? { ...item, shortcut: '' } : item;
  });
}

export const KINDS: { value: RuleKind; label: string; hint: string; example: string }[] = [
  { value: 'domain', label: t('Site'), hint: t('The site and its subdomains'), example: 'github.com' },
  { value: 'app', label: t('App'), hint: t('Any link clicked in this app'), example: 'Slack.exe' },
  { value: 'app+domain', label: t('App and site'), hint: t('Both have to match'), example: 'Slack.exe' },
  { value: 'url', label: t('Address starts with'), hint: t('One part of a site'), example: 'github.com/my-company' },
  { value: 'glob', label: t('Wildcard'), hint: t('* stands for any text, ? for one character'), example: '*.example.com/docs/*' },
  { value: 'regex', label: t('Regular expression'), hint: t('Matched against the whole link'), example: 'jira-\\d+' },
  { value: 'protocol', label: t('Site, opened in an app'), hint: t('Hands the link to a program such as Steam'), example: 'store.steampowered.com' },
];

/** The two halves of a rule's condition: where a link came from, and what it is. */
export function describeRule(rule: Rule): { app: string; link: string } {
  if (rule.type === 'app') return { app: rule.match ?? '', link: '' };
  const link = rule.type === 'app+domain' ? rule.domain : rule.match;
  return { app: rule.app ?? '', link: link ?? '' };
}

export interface UsedRule {
  /** What it applies to now, or did if it is gone. Very old entries do not say. */
  label: string;
  /** What it applied to when it opened the link, if that was something else. */
  before?: string;
  /** The rule itself, unless it is gone. */
  id?: string;
}

/** The rule that opened a link, found by its id. The number noted then may belong to another by now. */
export function usedRule(rules: readonly Rule[], { reason, rule: id }: Pick<HistoryRow, 'reason' | 'rule'>): UsedRule | null {
  const [, number, condition = ''] = /^Rule #(\d+)(?:: (.*))?$/s.exec(reason) ?? [];
  if (!number) return null;
  const isIt = (rule: Rule | undefined) => rule !== undefined && conditionOf(rule) === condition;
  // Up to version 0.8 only the place and the condition were noted.
  const atPlace = rules[Number(number) - 1];
  const older = () => (condition ? (isIt(atPlace) ? atPlace : rules.find(isIt)) : undefined);
  const rule = id ? rules.find((r) => r.id === id) : older();
  if (!rule) return { label: condition };
  const { app, link } = describeRule(rule);
  const label = [programName(app), rule.title, link].filter(Boolean).join(' · ');
  return { label, id: rule.id, ...(isIt(rule) ? {} : { before: condition }) };
}

/** Same result as `Rule::condition` in the core crate. */
export const conditionOf = (rule: Rule): string => Object.values(describeRule(rule)).filter(Boolean).join(' ');

const isSame = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

/** What a rule applies to, the same for two that always match together. */
function matchOf(rule: Rule): string[] {
  const { app, link } = describeRule(rule);
  const isPattern = rule.type === 'url' || rule.type === 'glob' || rule.type === 'regex';
  // Steam and the like are websites too, and only open somewhere else.
  const kind = isPattern || rule.type === 'app' ? rule.type : 'site';
  return [kind, app.trim().toLowerCase(), rule.title?.trim().toLowerCase() ?? '', isPattern ? link.trim() : link.trim().toLowerCase()];
}

/**
 * A rule for the same links at the same times, so that one of the two would do
 * nothing. One for a single space may differ from one for all, and links that an
 * app cannot open go on to the next rule. One for x.com also counts for www.x.com.
 */
export function duplicateOf(rules: readonly Rule[], rule: Rule): Rule | undefined {
  const spaces = rule.spaces ?? [];
  const isForSame = ({ spaces: others = [] }: Rule) => (spaces.length === 0 ? others.length === 0 : others.some((id) => spaces.includes(id)));
  const goesOn = (r: Rule) => !!(r.open_app ?? rule.open_app) && r.open_app !== rule.open_app;
  const wanted = matchOf(rule);
  const withoutWww = wanted.map((part) => (wanted[0] === 'site' ? part.replace(/^www\./, '') : part));
  const isMatch = (r: Rule) => [wanted, withoutWww].some((match) => isSame(matchOf(r), match));
  return rules.find((r) => r.id !== rule.id && isMatch(r) && isSame(r.schedule, rule.schedule) && isForSame(r) && !goesOn(r));
}

/** The rule a suggestion stands for. */
export function suggestedRule({ site, app, browser, open_app }: Suggestion): Rule {
  const condition = site ? { type: 'domain' as const, match: site } : { type: 'app' as const, match: app };
  return { id: crypto.randomUUID().slice(0, 8), enabled: true, ...condition, browser, ...(open_app ? { open_app } : {}) };
}

/** Whatever order their fields are in. */
export function isSameRule(a: Rule, b: Rule): boolean {
  const [x, y] = [a, b].map((r) => JSON.stringify(Object.entries(r).sort(([m], [n]) => (m < n ? -1 : 1))));
  return x === y;
}

/** Drop fields that do not belong to the rule's type, so they cannot linger. */
export function cleanRule(rule: Rule): Rule {
  const { match, app, title, domain, protocol, open_app, ask, block, private: isPrivate, spaces, schedule, ...rest } = rule;
  const trimmed = (key: string, value: string | undefined) =>
    value?.trim() ? { [key]: value.trim() } : {};
  const isPair = rule.type === 'app+domain';
  const isBrowser = rule.type !== 'protocol' && !block && !ask && !open_app;
  const other = block ? { block } : ask ? { ask } : open_app ? { open_app } : {};
  return {
    ...rest,
    browser: isBrowser ? rule.browser : '',
    ...(rule.type === 'protocol' ? {} : other),
    ...(isBrowser && isPrivate ? { private: true } : {}),
    ...(spaces?.length ? { spaces } : {}),
    ...(schedule ? { schedule } : {}),
    ...(isPair ? trimmed('domain', domain) : trimmed('match', match)),
    ...(rule.type === 'app' ? {} : trimmed('app', app)),
    ...trimmed('title', title),
    ...(rule.type === 'protocol' ? trimmed('protocol', protocol) : {}),
  };
}

export function hostOf(url: string): string {
  try {
    return new URL(url).hostname;
  } catch {
    return '';
  }
}

/** The host as written, and what follows it. Credentials before it are left out. */
export function splitUrl(url: string): { host: string; rest: string } {
  const [, authority = '', rest = ''] = /^https?:\/\/([^/?#\\]*)(.*)$/is.exec(url) ?? [];
  const host = authority.slice(authority.lastIndexOf('@') + 1);
  return host ? { host, rest } : { host: '', rest: url };
}

/** Score of a subsequence match, higher is better, or null if there is none. */
export function fuzzy(query: string, text: string): number | null {
  const [q, t] = [query.trim().toLowerCase(), text.toLowerCase()];
  const at = t.indexOf(q);
  if (at >= 0) return 1000 - at;
  let from = 0;
  let score = 0;
  for (const c of q.replace(/\s+/g, '')) {
    const found = t.indexOf(c, from);
    if (found < 0) return null;
    score -= found - from;
    from = found + 1;
  }
  return score;
}

/** `Slack.exe` reads better as `Slack`. */
export function programName(app: string): string {
  const name = app.replace(/\.exe$/i, '');
  return name.charAt(0).toUpperCase() + name.slice(1);
}

const clock = new Intl.DateTimeFormat([], { hour: '2-digit', minute: '2-digit' });
export const formatTime = (seconds: number): string => clock.format(seconds * 1000);

/** A time such as `17:00` the way Windows writes it. */
export function formatClock(time: string): string {
  const [hour = 0, minute = 0] = time.split(':').map(Number);
  return Number.isNaN(hour + minute) ? time : clock.format(new Date(2000, 0, 1, hour, minute));
}

/** Heading for a day such as `2026-12-26`. */
export function formatDay(day: string, now = new Date()): string {
  const [year = 0, month = 1, date = 1] = day.split('-').map(Number);
  const start = new Date(year, month - 1, date);
  // Counted in calendar days: some days have 23 or 25 hours.
  const isDaysAgo = (n: number) =>
    start.toDateString() === new Date(now.getFullYear(), now.getMonth(), now.getDate() - n).toDateString();
  if (isDaysAgo(0)) return t('Today');
  if (isDaysAgo(1)) return t('Yesterday');
  return start.toLocaleDateString(locale(), {
    weekday: 'long',
    day: 'numeric',
    month: 'long',
    ...(year === now.getFullYear() ? {} : { year: 'numeric' }),
  });
}

/** A date such as `2026-12-26` in words. */
export const formatDate = (day: string): string => {
  const [year = 0, month = 1, date = 1] = day.split('-').map(Number);
  return new Date(year, month - 1, date).toLocaleDateString(locale(), { day: 'numeric', month: 'short', year: 'numeric' });
};

/** When the last check for updates was, in seconds since 1970 or 0. */
export function formatChecked(seconds: number, now = new Date()): string {
  if (seconds === 0) return t('Not checked yet');
  const at = new Date(seconds * 1000);
  const day = [at.getFullYear(), at.getMonth() + 1, at.getDate()].join('-');
  return t('Last checked: {0}, {1}', formatDay(day, now).replace(/^[TY]/, (l) => l.toLowerCase()), formatTime(seconds));
}
