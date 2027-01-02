import { t } from './i18n';
/** Taking over settings from a file. The file may come from anyone. */
import { brandOf, cleanRule, prettify, uniqueKey } from './logic';
import { activeSpace, allSpaces, HOME, isFull, settingsIn, withOwn } from './spaces';
import type { Browser, Config, Detected, DetectedApp, Incoming, LinkApp, PopupItem, Rule, Space } from './types';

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
  /** Betterlink finds the very same thing on this computer itself. */
  isTrusted: boolean;
  isMissing: boolean;
}

export interface Merged {
  config: Config;
  browsers: number;
  apps: number;
  rules: number;
  spaces: number;
  /** Spaces of the file there is no room for. */
  leftOutSpaces: number;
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
  const sites = visible(app.sites.join(', ')) || t('no sites');
  return `${opens(app)}\n${app.always ? t('Always opens') : t('Offered for')}: ${sites}`;
}

/** Exactly what Betterlink would set up by itself, or less. */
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
    .map((address) => entry(`address:${address}`, t('Rule that opens an app'), visible(address), found.apps.some((d) => d.app.link?.split('{')[0] === address)));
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

/** From a key in the file to the one here. */
type Keys = ReadonlyMap<string, string>;
const here = (theirs: readonly string[], keys: Keys): string[] => [...new Set(theirs.flatMap((k) => keys.get(k) ?? []))];

/** The popup list of a file with the browsers here, or null if none of them is. */
function placedItems(theirs: readonly PopupItem[], browsers: Keys): PopupItem[] | null {
  const items = theirs.flatMap((i) => {
    const browser = browsers.get(i.browser);
    return browser ? [{ ...i, browser }] : [];
  });
  const once = items.filter((i, at) => items.findIndex((o) => o.browser === i.browser) === at);
  return once.length > 0 ? once : null;
}

/** Those the file leaves unused, and those here that it knows nothing about. */
function placedUnused(own: readonly string[], theirs: readonly string[], keys: Keys): string[] {
  const known = new Set(keys.values());
  return [...own.filter((k) => !known.has(k)), ...here(theirs, keys)];
}

/** The preferences of a file, without what belongs to this computer. */
function preferences(own: Config, theirs: Config, browsers: Keys, apps: Keys): Config {
  const default_browser = browsers.get(theirs.default_browser) ?? own.default_browser;
  return {
    ...own,
    popup_items: placedItems(theirs.popup_items, browsers) ?? own.popup_items,
    default_browser,
    unused_browsers: placedUnused(own.unused_browsers, theirs.unused_browsers, browsers).filter((k) => k !== default_browser),
    unused_apps: placedUnused(own.unused_apps, theirs.unused_apps, apps),
    popup_enabled: theirs.popup_enabled,
    popup_keybind: theirs.popup_keybind,
    default_click_action: theirs.default_click_action,
    keybind_click_action: theirs.keybind_click_action,
    copied_link_key: theirs.copied_link_key,
    next_space_key: theirs.next_space_key,
    theme: theirs.theme,
    language: theirs.language,
    skip_redirects: theirs.skip_redirects,
    strip_params: theirs.strip_params,
    short_links: theirs.short_links,
    notices: theirs.notices,
  };
}

/** Only what tells a space apart, for when the preferences are not wanted. */
const bare = ({ id, name, icon, color }: Space): Space => ({ id, name, icon, color });

/** A space with the browsers and apps here. What it does not say is taken from the first one. */
function placedSpace(space: Space, browsers: Keys, apps: Keys): Space {
  const { default_browser = '', popup_items, unused_browsers, unused_apps, always_apps, ...rest } = space;
  const browser = browsers.get(default_browser);
  const items = popup_items && placedItems(popup_items, browsers);
  return {
    ...rest,
    ...(browser ? { default_browser: browser } : {}),
    ...(items ? { popup_items: items } : {}),
    ...(unused_browsers ? { unused_browsers: here(unused_browsers, browsers) } : {}),
    ...(unused_apps ? { unused_apps: here(unused_apps, apps) } : {}),
    ...(always_apps ? { always_apps: here(always_apps, apps) } : {}),
  };
}

/** Where each space of the file ends up here, by name, and those that are new. */
function placedSpaces(own: Config, wanted: readonly Space[], browsers: Keys, apps: Keys) {
  const keys = new Map<string, string>([[HOME, HOME]]);
  const added: Space[] = [];
  let leftOut = 0;
  const nameOf = (s: Space) => s.name.trim().toLowerCase();
  for (const space of wanted) {
    const known = [own.home, ...own.spaces, ...added].find((s) => nameOf(s) === nameOf(space));
    if (!known && isFull({ ...own, spaces: [...own.spaces, ...added] })) {
      leftOut += 1;
      continue;
    }
    const next = known ?? { ...placedSpace(space, browsers, apps), id: crypto.randomUUID().slice(0, 8) };
    if (!known) added.push(next);
    keys.set(space.id, next.id);
  }
  return { keys, added, leftOut };
}

/** New programs are for one space, as when they are added by hand. A space without a browser needs them. */
function withUnused(config: Config, own: Config, id: string, browsers: readonly string[], apps: readonly string[]): Config {
  if (browsers.length + apps.length === 0) return config;
  return allSpaces(own).filter((s) => s.id !== id).reduce((c, s) => {
    const { default_browser, unused_browsers, unused_apps } = settingsIn(own, s);
    const hasBrowser = Object.hasOwn(own.browsers, default_browser);
    return withOwn(c, s.id, { unused_browsers: [...unused_browsers, ...(hasBrowser ? browsers : [])], unused_apps: [...unused_apps, ...apps] });
  }, config);
}

export function merge(own: Config, theirs: Config, choice: Choice, now = new Date()): Merged {
  const taken = { ...own.browsers, ...own.apps };
  const browsers = placed(theirs.browsers, 'browser', (k, b) => ownBrowser(own, k, b), (k, b) => b.display_name || k, taken, choice.programs);
  const apps = placed(theirs.apps, 'app', (k, a) => ownApp(own, k, a), (k, a) => a.name || k, { ...taken, ...browsers.added }, choice.programs);
  const knownAddresses = new Set(own.rules.map(addressOf));

  const isUsed = (s: Space) => choice.rules !== 'skip' && theirs.rules.some((r) => r.spaces?.includes(s.id));
  const spaces = placedSpaces(own, choice.hasPreferences ? theirs.spaces : theirs.spaces.filter(isUsed).map(bare), browsers.keys, apps.keys);

  /** Without any of its spaces a rule would always apply, so it is turned off. */
  const inSpaces = (rule: Rule): Rule => {
    if (!rule.spaces?.length) return rule;
    const { spaces: ids, ...rest } = rule;
    const here = ids.flatMap((id) => spaces.keys.get(id) ?? []);
    return here.length > 0 ? { ...rest, spaces: here } : { ...rest, enabled: false };
  };

  /** The rule as it works here, or null if something it needs is missing. */
  const adapt = (rule: Rule): Rule | null => {
    const address = addressOf(rule);
    if (rule.type === 'protocol') return knownAddresses.has(address) || choice.programs.includes(`address:${address}`) ? rule : null;
    if (rule.ask || rule.block) return rule;
    const app = rule.open_app && apps.keys.get(rule.open_app);
    if (rule.open_app) return app ? { ...rule, open_app: app } : null;
    const browser = browsers.keys.get(rule.browser);
    return browser ? { ...rule, browser } : null;
  };
  const wanted = choice.rules === 'skip' ? [] : theirs.rules;
  const usable = wanted.map(adapt).filter((r) => r !== null).map(inSpaces);
  const kept = choice.rules === 'replace' ? [] : own.rules;
  const existing = new Set(kept.map(essence));
  const fresh = usable.filter((r) => !existing.has(essence(r))).map((r) => ({ ...r, id: crypto.randomUUID().slice(0, 8) }));

  const base = choice.hasPreferences ? preferences(own, theirs, browsers.keys, apps.keys) : own;
  const keptApps = Object.entries(theirs.apps).flatMap(([key, app]) => {
    const mine = own.apps[ownApp(own, key, app) ?? ''];
    const isSame = !mine || (mine.always === app.always && [...mine.sites].sort().join() === [...app.sites].sort().join());
    return isSame ? [] : [mine.name];
  });
  const config: Config = {
    ...base,
    browsers: { ...own.browsers, ...browsers.added },
    apps: { ...own.apps, ...apps.added },
    default_browser: base.default_browser || (Object.keys(browsers.added)[0] ?? ''),
    rules: [...kept, ...fresh],
    spaces: [...own.spaces, ...spaces.added],
  };
  // The preferences are those of the first space.
  const target = choice.hasPreferences ? HOME : activeSpace(own, now).id;
  return {
    config: withUnused(config, own, target, Object.keys(browsers.added), Object.keys(apps.added)),
    browsers: Object.keys(browsers.added).length,
    apps: Object.keys(apps.added).length,
    rules: fresh.length,
    spaces: spaces.added.length,
    leftOutSpaces: spaces.leftOut,
    leftOut: wanted.length - usable.length,
    keptApps,
  };
}
