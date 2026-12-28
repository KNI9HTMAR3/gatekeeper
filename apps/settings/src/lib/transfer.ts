/** Taking over settings from a file. The file may come from anyone. */
import { brandOf, cleanRule, prettify, uniqueKey } from './logic';
import type { Browser, Config, Detected, DetectedApp, Incoming, LinkApp, Rule } from './types';

export type RulesMode = 'add' | 'replace' | 'skip';

export interface Choice {
  /** Ids of the programs the user allows. */
  programs: readonly string[];
  rules: RulesMode;
  hasPreferences: boolean;
}

/** Something the file would start or hand links to, which is not set up here. */
export interface Program {
  id: string;
  name: string;
  /** Everything that would run, so that nothing stays hidden. */
  detail: string;
  /** Gatekeeper finds the very same thing on this computer itself. */
  isTrusted: boolean;
  isMissing: boolean;
}

export interface Merged {
  config: Config;
  browsers: number;
  apps: number;
  rules: number;
  /** Rules that need a program that was not allowed. */
  leftOut: number;
  /** Apps that are set up here for other sites than in the file. */
  keptApps: string[];
}

interface Found {
  browsers: readonly Detected[];
  apps: readonly DetectedApp[];
}

const commandLine = (p: { command?: string; args?: string[] }) => [p.command ?? '', ...(p.args ?? [])];
const isSameBrowser = (a: Browser, b: Browser) =>
  commandLine(a).join('\n').toLowerCase() === commandLine(b).join('\n').toLowerCase();

/** Characters that are invisible or could disguise a command are written out. */
export function visible(text: string): string {
  return text.replace(/(?! )[\p{C}\p{Z}\p{Default_Ignorable_Code_Point}\u2800]/gu, (c) => `\\u{${c.codePointAt(0)?.toString(16)}}`);
}

const quoted = (parts: readonly string[]) =>
  visible(parts.map((p) => (/\s/.test(p) ? `"${p}"` : p)).join(' '));

/** Several entries may do the same, so the name decides. */
const preferred = (key: string, same: readonly string[]) => (same.includes(key) ? key : same[0]);

/** The browser here that stands for one in the file, if any. */
function ownBrowser(own: Config, key: string, browser: Browser): string | undefined {
  const same = preferred(key, Object.keys(own.browsers).filter((k) => own.browsers[k] && isSameBrowser(own.browsers[k], browser)));
  if (same) return same;
  const namesake = Object.hasOwn(own.browsers, key) ? own.browsers[key] : undefined;
  const brand = brandOf(browser);
  const args = (b: Browser) => b.args.join('\n').toLowerCase();
  // Other arguments mean another profile, which must not be mixed up.
  const isMoved = namesake && brand && brandOf(namesake) === brand && args(namesake) === args(browser);
  return isMoved ? key : undefined;
}

const opens = (a: LinkApp) => (a.command ? quoted(commandLine(a)) : visible(a.link ?? ''));

function ownApp(own: Config, key: string, app: LinkApp): string | undefined {
  const same = Object.keys(own.apps).filter((k) => own.apps[k] && opens(own.apps[k]) === opens(app));
  return preferred(key, same);
}

/** An app also decides which links it gets, so that is part of what is shown. */
function appDetail(app: LinkApp): string {
  const sites = visible(app.sites.join(', ')) || 'no sites';
  return `${opens(app)}\n${app.always ? 'Always opens' : 'Offered for'}: ${sites}`;
}

/** Exactly what Gatekeeper would set up by itself, or less. */
const isDetectedApp = (app: LinkApp, { apps }: Found) =>
  !app.command &&
  !app.always &&
  apps.some((d) => !d.app.command && d.app.link === app.link && app.sites.every((s) => d.app.sites.includes(s)));

const isDetectedBrowser = (browser: Browser, { browsers }: Found) =>
  browsers.some((d) => isSameBrowser(d.browser, browser) && brandOf(d.browser) === brandOf(browser));

const addressOf = (rule: Rule) => (rule.type === 'protocol' ? (rule.protocol ?? '') : '');

/** What the user has to decide about before the file is used. */
export function programsIn(own: Config, { config, missing }: Incoming, found: Found): Program[] {
  const entry = (id: string, name: string, detail: string, isTrusted: boolean) => ({
    id, name: visible(name), detail, isTrusted, isMissing: missing.includes(id),
  });
  const browsers = Object.entries(config.browsers)
    .filter(([key, b]) => !ownBrowser(own, key, b))
    .map(([key, b]) =>
      entry(`browser:${key}`, b.display_name || prettify(key), quoted(commandLine(b)), isDetectedBrowser(b, found)),
    );
  const apps = Object.entries(config.apps)
    .filter(([key, a]) => !ownApp(own, key, a))
    .map(([key, a]) =>
      entry(`app:${key}`, a.name || prettify(key), appDetail(a), isDetectedApp(a, found)),
    );
  const known = new Set(own.rules.map(addressOf));
  const addresses = [...new Set(config.rules.map(addressOf))]
    .filter((address) => address && !known.has(address))
    .map((address) => entry(`address:${address}`, 'Rule that opens an app', visible(address), found.apps.some((d) => d.app.link?.split('{')[0] === address)));
  return [...browsers, ...apps, ...addresses];
}

/** Where each browser or app of the file ends up here. Those not allowed are absent. */
function placed<T>(
  items: Record<string, T>,
  kind: 'browser' | 'app',
  own: (key: string, item: T) => string | undefined,
  nameOf: (key: string, item: T) => string,
  taken: Record<string, unknown>,
  allowed: readonly string[],
): { keys: Map<string, string>; added: Record<string, T> } {
  const keys = new Map<string, string>();
  const added: Record<string, T> = {};
  for (const [key, item] of Object.entries(items)) {
    const existing = own(key, item);
    if (existing) keys.set(key, existing);
    else if (allowed.includes(`${kind}:${key}`)) {
      // Assigning to that name would not add an entry.
      const isFree = key !== '__proto__' && !Object.hasOwn(taken, key) && !Object.hasOwn(added, key);
      const free = isFree ? key : uniqueKey(nameOf(key, item), { ...taken, ...added });
      added[free] = item;
      keys.set(key, free);
    }
  }
  return { keys, added };
}

const essence = (rule: Rule) => {
  const { id: _id, ...rest } = cleanRule(rule);
  return JSON.stringify(Object.entries(rest).sort(([a], [b]) => (a < b ? -1 : 1)));
};

/** The preferences of a file, without what belongs to this computer. */
function preferences(own: Config, theirs: Config, browsers: ReadonlyMap<string, string>): Config {
  const items = theirs.popup_items.flatMap((i) => {
    const browser = browsers.get(i.browser);
    return browser ? [{ ...i, browser }] : [];
  });
  const popup_items = items.filter((i, at) => items.findIndex((o) => o.browser === i.browser) === at);
  return {
    ...own,
    popup_items: popup_items.length > 0 ? popup_items : own.popup_items,
    default_browser: browsers.get(theirs.default_browser) ?? own.default_browser,
    popup_enabled: theirs.popup_enabled,
    popup_keybind: theirs.popup_keybind,
    default_click_action: theirs.default_click_action,
    keybind_click_action: theirs.keybind_click_action,
    theme: theirs.theme,
    skip_redirects: theirs.skip_redirects,
    strip_params: theirs.strip_params,
  };
}

export function merge(own: Config, theirs: Config, choice: Choice): Merged {
  const taken = { ...own.browsers, ...own.apps };
  const browsers = placed(theirs.browsers, 'browser', (k, b) => ownBrowser(own, k, b), (k, b) => b.display_name || k, taken, choice.programs);
  const apps = placed(theirs.apps, 'app', (k, a) => ownApp(own, k, a), (k, a) => a.name || k, { ...taken, ...browsers.added }, choice.programs);
  const knownAddresses = new Set(own.rules.map(addressOf));

  /** The rule as it works here, or null if something it needs is missing. */
  const adapt = (rule: Rule): Rule | null => {
    const address = addressOf(rule);
    if (rule.type === 'protocol') return knownAddresses.has(address) || choice.programs.includes(`address:${address}`) ? rule : null;
    if (rule.ask) return rule;
    const app = rule.open_app && apps.keys.get(rule.open_app);
    if (rule.open_app) return app ? { ...rule, open_app: app } : null;
    const browser = browsers.keys.get(rule.browser);
    return browser ? { ...rule, browser } : null;
  };
  const wanted = choice.rules === 'skip' ? [] : theirs.rules;
  const usable = wanted.map(adapt).filter((r) => r !== null);
  const kept = choice.rules === 'replace' ? [] : own.rules;
  const existing = new Set(kept.map(essence));
  const fresh = usable.filter((r) => !existing.has(essence(r))).map((r) => ({ ...r, id: crypto.randomUUID().slice(0, 8) }));

  const base = choice.hasPreferences ? preferences(own, theirs, browsers.keys) : own;
  const keptApps = Object.entries(theirs.apps).flatMap(([key, app]) => {
    const mine = own.apps[ownApp(own, key, app) ?? ''];
    const isSame = !mine || (mine.always === app.always && [...mine.sites].sort().join() === [...app.sites].sort().join());
    return isSame ? [] : [mine.name];
  });
  return {
    config: {
      ...base,
      browsers: { ...own.browsers, ...browsers.added },
      apps: { ...own.apps, ...apps.added },
      default_browser: base.default_browser || (Object.keys(browsers.added)[0] ?? ''),
      rules: [...kept, ...fresh],
    },
    browsers: Object.keys(browsers.added).length,
    apps: Object.keys(apps.added).length,
    rules: fresh.length,
    leftOut: wanted.length - usable.length,
    keptApps,
  };
}
