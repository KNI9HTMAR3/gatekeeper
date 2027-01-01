/** Spaces: which one is on, and edits to them. Decides like `spaces.rs` in the core crate. */
import looks from '../../../../assets/spaces.json';
import { move } from './logic';
import { covers, minutesOf, nextChange, scheduleProblem } from './schedule';
import type { Browser, ClickAction, Config, LinkApp, Modifier, PopupItem, Rule, Space, Theme } from './types';

/** Id of the first space. Its settings are those of the config itself. */
export const HOME = 'home';
export const ICONS: Record<string, string> = looks.icons;
export const COLORS: Record<string, Record<Theme, string>> = looks.colors;
const FALLBACK = { icon: 'star', color: 'green' };

/** Clocks are set back by an hour or two. More than that is a wrong clock. */
const CLOCK_SLACK = 120;

/** What each space has for itself. */
export interface Own {
  default_browser: string;
  popup_items: PopupItem[];
  default_click_action: ClickAction;
  popup_enabled: boolean;
  popup_keybind: Modifier;
  keybind_click_action: ClickAction;
  unused_browsers: string[];
  unused_apps: string[];
  always_apps: string[];
}

const known = <T>(all: Record<string, T>, name: string): T | undefined => (Object.hasOwn(all, name) ? all[name] : undefined);

/** The character for an icon in the icon font of Windows. */
export const glyphOf = (icon: string): string => String.fromCodePoint(parseInt(known(ICONS, icon) ?? ICONS[FALLBACK.icon] ?? '', 16) || 0x2022);
export const colorOf = (color: string, theme: Theme): string => `#${(known(COLORS, color) ?? COLORS[FALLBACK.color])?.[theme]}`;

export const allSpaces = (config: Config): Space[] => [config.home, ...config.spaces];
export const spaceById = (config: Config, id: string): Space | undefined => allSpaces(config).find((s) => s.id === id);

/** The first space whose time it is. */
const scheduledSpace = (config: Config, now: Date): Space =>
  config.spaces.find((s) => s.schedule && covers(s.schedule, now)) ?? config.home;

/** The one picked by hand, until some space is next scheduled to begin or end. */
function pickedSpace(config: Config, now: Date): Space | undefined {
  const changes = config.spaces.flatMap((s) => (s.schedule ? [nextChange(s.schedule, config.picked_at)] : []));
  const isOver = changes.some((at) => at !== null && at <= minutesOf(now));
  const isOdd = changes.length > 0 && config.picked_at > minutesOf(now) + CLOCK_SLACK;
  return isOver || isOdd ? undefined : spaceById(config, config.space);
}

export const activeSpace = (config: Config, now: Date): Space => pickedSpace(config, now) ?? scheduledSpace(config, now);

/** The change that turns on a space. If it is its time anyway, nothing has to be remembered. */
export const picking = (config: Config, id: string, now: Date): Pick<Config, 'space' | 'picked_at'> =>
  scheduledSpace(config, now).id === id ? { space: '', picked_at: 0 } : { space: id, picked_at: minutesOf(now) };

/** What applies in a space. */
export function settingsIn(config: Config, space: Space): Own {
  const isHome = space.id === HOME;
  const from = isHome ? config : space;
  const { default_browser = '' } = from;
  return {
    default_browser: Object.hasOwn(config.browsers, default_browser) ? default_browser : config.default_browser,
    popup_items: from.popup_items ?? config.popup_items,
    default_click_action: from.default_click_action ?? config.default_click_action,
    popup_enabled: from.popup_enabled ?? config.popup_enabled,
    popup_keybind: from.popup_keybind ?? config.popup_keybind,
    keybind_click_action: from.keybind_click_action ?? config.keybind_click_action,
    unused_browsers: from.unused_browsers ?? [],
    unused_apps: from.unused_apps ?? [],
    always_apps: (isHome ? undefined : space.always_apps) ?? Object.keys(config.apps).filter((key) => config.apps[key]?.always),
  };
}

const withSpace = (config: Config, id: string, change: (space: Space) => Space): Config =>
  id === HOME ? { ...config, home: change(config.home) } : { ...config, spaces: config.spaces.map((s) => (s.id === id ? change(s) : s)) };

/** Change settings in one space only. */
export function withOwn(config: Config, id: string, change: Partial<Own>): Config {
  if (id !== HOME) return withSpace(config, id, (space) => ({ ...space, ...change }));
  const { always_apps: always, ...rest } = change;
  const apps = Object.fromEntries(Object.entries(config.apps).map(([key, app]) => [key, { ...app, always: always?.includes(key) ?? app.always }]));
  return { ...config, ...rest, ...(always ? { apps } : {}) };
}

/** Stop using a browser in one space. The default browser of the space always stays. */
export function withoutBrowserIn(config: Config, id: string, key: string): Config {
  const space = spaceById(config, id);
  if (!space) return config;
  const own = settingsIn(config, space);
  if (own.default_browser === key) return config;
  return withOwn(config, id, {
    unused_browsers: [...own.unused_browsers.filter((k) => k !== key), key],
    popup_items: own.popup_items.filter((i) => i.browser !== key),
  });
}

/** Add browsers to one space. The others can take them from the unused ones, or need them if they have none. */
export function withBrowsers(config: Config, id: string, added: Record<string, Browser>): Config {
  const keys = Object.keys(added);
  const next = { ...config, browsers: { ...config.browsers, ...added } };
  return allSpaces(config).reduce((c, space) => {
    const own = settingsIn(config, space);
    if (!Object.hasOwn(config.browsers, own.default_browser)) return withOwn(c, space.id, { default_browser: keys[0] ?? '' });
    return space.id === id ? c : withOwn(c, space.id, { unused_browsers: [...own.unused_browsers, ...keys] });
  }, next);
}

/** Likewise for apps. */
export function withApps(config: Config, id: string, added: Record<string, LinkApp>): Config {
  const next = { ...config, apps_found: true, apps: { ...config.apps, ...added } };
  return allSpaces(config)
    .filter((s) => s.id !== id)
    .reduce((c, s) => withOwn(c, s.id, { unused_apps: [...settingsIn(config, s).unused_apps, ...Object.keys(added)] }), next);
}

/** The rules of a space and those for all, as they apply there: its own come first. */
export function rulesIn(config: Config, id: string): { own: Rule[]; shared: Rule[] } {
  const isKnown = (space: string) => spaceById(config, space) !== undefined;
  return {
    own: config.rules.filter((r) => r.spaces?.includes(id)),
    // One that is only for deleted spaces would otherwise be nowhere to be found.
    shared: config.rules.filter((r) => !r.spaces?.some(isKnown)),
  };
}

/**
 * The number a rule has now on the Rules page: on the page of the first of these
 * spaces that lists it. 0 if none does.
 */
export function numberOf(config: Config, rule: string, spaces: readonly string[]): number {
  const places = spaces.map((id) => {
    const { own, shared } = rulesIn(config, id);
    return [...own, ...shared].findIndex((r) => r.id === rule) + 1;
  });
  return places.find((n) => n > 0) ?? 0;
}

/** The same rules with some of them in another order. All others keep their places. */
export function reordered(rules: readonly Rule[], moved: readonly Rule[]): Rule[] {
  const inOrder = moved.flatMap(({ id }) => rules.find((r) => r.id === id) ?? []);
  const ids = new Set(inOrder.map((r) => r.id));
  const next = inOrder.values();
  return rules.map((rule) => (ids.has(rule.id) ? (next.next().value ?? rule) : rule));
}

/** Whether a rule needs a browser, an app or a space that was added but not saved yet. */
export function needsUnsaved(rule: Rule, draft: Config, saved: Config): boolean {
  const isNew = (kind: 'browsers' | 'apps', key = '') => Object.hasOwn(draft[kind], key) && !Object.hasOwn(saved[kind], key);
  const isNewSpace = (id: string) => spaceById(draft, id) !== undefined && !spaceById(saved, id);
  return isNew('browsers', rule.browser) || isNew('apps', rule.open_app) || (rule.spaces ?? []).some(isNewSpace);
}

/** For which spaces a rule made in this one is. */
export const spacesOfNew = (config: Config, id: string): Pick<Rule, 'spaces'> => (config.spaces.length > 0 ? { spaces: [id] } : {});

/** The space that a history entry belongs to. Decides like `Space::has_opened`. */
export const spaceOfEntry = (config: Config, noted: string): Space | undefined =>
  allSpaces(config).find((s) => s.id === (noted || HOME));

/** A colour that no other space has, if there is one. */
export function freeColor(config: Config): string {
  const used = allSpaces(config).map((s) => s.color);
  return Object.keys(COLORS).find((c) => !used.includes(c)) ?? FALLBACK.color;
}

/** An icon that no other space has, if there is one. */
export function freeIcon(config: Config): string {
  const used = allSpaces(config).map((s) => s.icon);
  return Object.keys(ICONS).find((i) => !used.includes(i)) ?? FALLBACK.icon;
}

/** More would not fit in the sidebar and the taskbar. */
export const MAX_SPACES = 7;
export const isFull = (config: Config): boolean => allSpaces(config).length >= MAX_SPACES;

/** Add a space that starts with the settings of `from`, and turn it on. */
export function addSpace(config: Config, looks: Pick<Space, 'id' | 'name' | 'icon' | 'color'>, from: Space, now: Date): Config {
  const next = { ...config, spaces: [...config.spaces, { ...settingsIn(config, from), ...looks }] };
  return { ...next, ...picking(next, looks.id, now) };
}

/** Make a change to the spaces themselves without going to another one because of it. */
function staying(config: Config, next: Config, now: Date): Config {
  const { id } = activeSpace(config, now);
  return { ...next, ...picking(next, id, now) };
}

/** Change what a space is called, how it looks or when it turns on. */
export const editSpace = (config: Config, id: string, change: Partial<Pick<Space, 'name' | 'icon' | 'color' | 'schedule'>>, now: Date): Config => {
  const next = withSpace(config, id, (space) => {
    const { schedule, ...rest } = { ...space, ...change };
    return schedule ? { ...rest, schedule } : rest;
  });
  return 'schedule' in change ? staying(config, next, now) : next;
};

/** Move a space to another place among those after the first. */
export function moveSpace(config: Config, id: string, to: number, now: Date): Config {
  const from = config.spaces.findIndex((s) => s.id === id);
  return staying(config, { ...config, spaces: move(config.spaces, from, to) }, now);
}

/** Rules that were only for this space are turned off: without it they would always apply. */
const rulesWithout = (rules: readonly Rule[], id: string): Rule[] =>
  rules.map((rule) => {
    if (!rule.spaces?.includes(id)) return rule;
    const { spaces, ...rest } = rule;
    const left = spaces.filter((s) => s !== id);
    return left.length > 0 ? { ...rest, spaces: left } : { ...rest, enabled: false };
  });

/** The second space takes the place of the first, with its id. The last one always stays. */
function removeHome(config: Config): Config {
  const [heir, ...spaces] = config.spaces;
  if (!heir) return config;
  const { name, icon, color } = heir;
  const rules = rulesWithout(config.rules, HOME).map((rule) =>
    rule.spaces ? { ...rule, spaces: rule.spaces.map((id) => (id === heir.id ? HOME : id)) } : rule,
  );
  return { ...withOwn(config, HOME, settingsIn(config, heir)), home: { id: HOME, name, icon, color }, spaces, rules, space: '', picked_at: 0 };
}

export function removeSpace(config: Config, id: string, now: Date): Config {
  if (id === HOME) return removeHome(config);
  const next = { ...config, spaces: config.spaces.filter((s) => s.id !== id), rules: rulesWithout(config.rules, id) };
  return activeSpace(config, now).id === id ? { ...next, space: '', picked_at: 0 } : staying(config, next, now);
}

/** Short enough for every place that shows it. */
export const MAX_NAME = 10;
const MIN_NAME = 3;
/** Marks and joiners are part of the letters of many languages. */
const PLAIN = /^[\p{L}\p{N}][\p{L}\p{M}\p{N}\u200C\u200D]*$/u;

/** What is wrong with a space, in words, or an empty string. */
export function spaceProblem(space: Space, others: readonly Space[]): string {
  const name = space.name.trim();
  if (!name) return 'Enter a name, such as Work';
  if (!PLAIN.test(name)) return 'Use only letters and numbers';
  if (name.length < MIN_NAME || name.length > MAX_NAME) return `Use ${MIN_NAME} to ${MAX_NAME} letters and numbers`;
  if (others.some((s) => s.name.trim().toLowerCase() === name.toLowerCase())) return `There is already a space called ${name}`;
  return space.schedule ? scheduleProblem(space.schedule) : '';
}

/** The names of the spaces a rule is for. */
export const spaceNames = (config: Config, ids: readonly string[] = []): string[] =>
  ids.map((id) => spaceById(config, id)?.name ?? 'a deleted space');

/** `Work`, `Work or Gaming`, `Work, Home or Gaming`. */
export const either = (names: readonly string[]): string =>
  names.length < 2 ? names.join() : `${names.slice(0, -1).join(', ')} or ${names.at(-1)}`;
