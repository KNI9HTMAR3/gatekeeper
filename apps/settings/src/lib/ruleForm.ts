import { t } from './i18n';
/** The rule editor asks in plain words. This turns the answers into a rule and back. */
import { cleanRule, programName } from './logic';
import type { Browser, HistoryRow, Rule, RuleKind } from './types';

/** What a rule looks at: the site, the app a link is clicked in, or something finer. */
export type Mode = 'site' | 'app' | 'pattern';

export interface RuleForm {
  mode: Mode;
  /** As typed or pasted. */
  site: string;
  /** Only this part of the site, if a link with a path was given. */
  isPart: boolean;
  /** Where links are clicked. Optional for a site. */
  app: string;
  /** Part of the window title, to tell windows of one app apart. */
  title: string;
}

/** The kinds of rules behind `pattern`. */
export const PATTERNS: readonly RuleKind[] = ['url', 'glob', 'regex', 'protocol'];

/** Suggestions beyond this many would be a list to read, not a shortcut. */
const MAX_SUGGESTIONS = 5;

export interface Site {
  /** As given, with `www.` and any port. A part of a site is matched to the letter. */
  authority: string;
  host: string;
  /** With its leading slash, or empty. */
  path: string;
}

/** The same hosts as in `betterlink_core::safelinks`. */
const SAFE_LINK = /^https?:\/\/(?:[^/?#]+\.safelinks\.protection\.(?:outlook\.com|office365\.us|partner\.outlook\.cn)\/|statics\.teams\.cdn\.office\.net\/evergreen-assets\/safelinks\/)/i;

/** The address behind a Safe Link of Outlook or Teams, or the text as it is. */
function unwrapped(text: string): string {
  if (!SAFE_LINK.test(text)) return text;
  const real = new URLSearchParams(text.split('?').slice(1).join('?')).get('url') ?? '';
  return /^https?:\/\//i.test(real) ? real : text;
}

/** A site from what people type or paste: `github.com`, or any link to it. */
export function readSite(text: string): Site {
  const [, scheme = '', rest = ''] = /^([a-z][a-z0-9+.-]*:\/\/)?(.*)$/is.exec(unwrapped(text.trim())) ?? [];
  const [authority = ''] = rest.split(/[/?#]/, 1);
  const given = authority.slice(authority.lastIndexOf('@') + 1);
  const host = given.replace(/:\d*$/, '');
  const path = rest.slice(authority.length).replace(/[?#].*$/s, '').replace(/\/+$/, '');
  // Nobody who pastes a link means only the www part of a site.
  return { authority: given, host: scheme ? host.replace(/^www\.(?=.+\.)/i, '') : host, path };
}

export function formOf(rule: Rule): RuleForm {
  const app = rule.app ?? '';
  const match = rule.match ?? '';
  const empty = { site: '', isPart: false, app, title: rule.title ?? '' };
  switch (rule.type) {
    case 'app':
      return { ...empty, mode: 'app', app: match };
    case 'domain':
      return { ...empty, mode: 'site', site: match };
    case 'app+domain':
      return { ...empty, mode: 'site', site: rule.domain ?? '' };
    case 'url': {
      // Only what the simple form can say without losing anything.
      const { authority, path } = readSite(match);
      return path && authority + path === match ? { ...empty, mode: 'site', site: match, isPart: true } : { ...empty, mode: 'pattern' };
    }
    default:
      return { ...empty, mode: 'pattern' };
  }
}

/** The rule that a form describes. Where it leads stays as it is. */
export function ruleOf(form: RuleForm, given: Rule): Rule {
  if (form.mode === 'pattern') return cleanRule(given);
  // Without an app, its field is not in sight.
  const rule = { ...given, title: form.app.trim() ? form.title : '' };
  const { match: _match, domain: _domain, app: _app, protocol: _protocol, ...rest } = rule;
  if (form.mode === 'app') return cleanRule({ ...rest, type: 'app', match: form.app });
  const { authority, host, path } = readSite(form.site);
  if (form.isPart && path) return cleanRule({ ...rest, type: 'url', match: authority + path, app: form.app });
  // Two ways to say the same. A rule stays with the one it has.
  if (rule.type === 'domain' && rule.app) return cleanRule({ ...rest, type: 'domain', match: host, app: form.app });
  if (form.app.trim()) return cleanRule({ ...rest, type: 'app+domain', domain: host, app: form.app });
  return cleanRule({ ...rest, type: 'domain', match: host });
}

/** The rule to go on with under Advanced, after filling in the simple form. */
export function toPattern(form: RuleForm, rule: Rule): Rule {
  const made = ruleOf(form, rule);
  if (made.type === 'url') return made;
  const app = form.mode === 'site' ? form.app : (rule.app ?? '');
  return PATTERNS.includes(rule.type) ? { ...rule, app } : { ...rule, type: 'glob', match: '', app };
}

/** What is missing in a form, in words, or an empty string. */
export function missingIn(form: RuleForm): string {
  if (form.mode === 'site' && !readSite(form.site).host) return t('Enter a website, such as github.com');
  if (form.mode === 'app' && !form.app.trim()) return t('Enter an app, such as Slack.exe');
  return '';
}

/** Most frequent first, each once whatever its case. */
function ranked(values: readonly string[]): string[] {
  const counts = values.filter(Boolean).reduce((map, value) => {
    const key = value.toLowerCase();
    const [name, n] = map.get(key) ?? [value, 0];
    return map.set(key, [name, n + 1]);
  }, new Map<string, [string, number]>());
  return [...counts.values()].sort((a, b) => b[1] - a[1]).map(([name]) => name);
}

/** Sites opened lately that no rule names yet. */
export function suggestSites(rows: readonly HistoryRow[], rules: readonly Rule[]): string[] {
  const known = new Set(rules.flatMap((r) => [r.match, r.domain]).map((s) => s?.toLowerCase()));
  return ranked(rows.map((r) => readSite(r.url).host))
    .filter((site) => !known.has(site.toLowerCase()))
    .slice(0, MAX_SUGGESTIONS);
}

/** What sets a window apart from others of its app, such as the workspace in `general - Acme - Slack`. */
export function suggestTitles(titles: readonly string[], app: string): string[] {
  const own = programName(app).toLowerCase();
  const parts = titles.flatMap((title) => title.split(/\s+[-–—|·•]\s+/)).map((part) => part.trim());
  return ranked(parts.filter((part) => part.length > 1 && part.toLowerCase() !== own)).slice(0, MAX_SUGGESTIONS);
}

/** Apps that links came from lately, then those that are open now. Not the browsers. */
export function suggestApps(
  rows: readonly HistoryRow[],
  open: readonly string[],
  browsers: Record<string, Browser>,
): string[] {
  const own = new Set(Object.values(browsers).map((b) => b.command.split(/[\\/]/).pop()?.toLowerCase()));
  return ranked([...ranked(rows.map((r) => r.app)), ...open])
    .filter((app) => !own.has(app.toLowerCase()))
    .slice(0, MAX_SUGGESTIONS);
}
