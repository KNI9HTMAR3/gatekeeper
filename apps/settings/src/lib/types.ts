/** Mirrors `betterlink_core::config`. Unknown fields must survive a round trip. */

export type ClickAction = 'rules' | 'popup_only' | 'popup_fallback';
export type Modifier = 'Shift' | 'Ctrl' | 'Alt';
export type Theme = 'dark' | 'light';
export type UpdateMode = 'ask' | 'auto' | 'off';
export type RuleKind = 'domain' | 'app' | 'app+domain' | 'url' | 'glob' | 'regex' | 'protocol';

export interface Browser {
  command: string;
  args: string[];
  _browser_type?: string;
  display_name?: string;
  /** Id of a container in Firefox. */
  container?: string;
}

export interface LinkApp {
  name: string;
  /** `example.com` or `example.com/part`. */
  sites: string[];
  /** The app's own address with placeholders, unless `command` is set. */
  link?: string;
  command?: string;
  args?: string[];
  shortcut?: string;
  always: boolean;
}

export interface Rule {
  id: string;
  enabled: boolean;
  type: RuleKind;
  match?: string;
  app?: string;
  /** Part of the title of the window the link is clicked in. */
  title?: string;
  domain?: string;
  browser: string;
  protocol?: string;
  /** Opens in this app instead of `browser`. */
  open_app?: string;
  /** Shows the popup instead of opening `browser`. */
  ask?: boolean;
  /** Does not open these links. */
  block?: boolean;
  /** Opens in a private window, or not at all. Only for browsers. */
  private?: boolean;
  /** Ids of the spaces it is for. Absent means all. */
  spaces?: string[];
  /** When it applies. Absent means always. */
  schedule?: Schedule;
}

/** When a rule applies or a space turns on by itself. */
export interface Schedule {
  /** 1 is Monday, 7 is Sunday. */
  days: number[];
  /** `09:00`. Later than `to` means until the next day, the same all day. */
  from: string;
  to: string;
  /** First and last day, such as `2026-12-30`. Absent means no limit. */
  first_day?: string;
  last_day?: string;
}

/** The settings of one space. The core crate fills in those that are missing. */
export interface Space {
  id: string;
  name: string;
  /** Names from `assets/spaces.json`. */
  icon: string;
  color: string;
  default_browser?: string;
  popup_items?: PopupItem[];
  default_click_action?: ClickAction;
  popup_enabled?: boolean;
  popup_keybind?: Modifier;
  keybind_click_action?: ClickAction;
  /** Keys of the browsers that are not used here. */
  unused_browsers?: string[];
  unused_apps?: string[];
  /** Keys of the apps that open their links without asking. In the first space that is `LinkApp.always`. */
  always_apps?: string[];
  schedule?: Schedule;
}

export interface PopupItem {
  browser: string;
  shortcut: string;
}

export interface Config {
  version: number;
  browsers: Record<string, Browser>;
  apps: Record<string, LinkApp>;
  /** Installed apps were added, or the user decided. They are never added again. */
  apps_found: boolean;
  rules: Rule[];
  /** The first space. The settings below are its own. */
  home: Space;
  spaces: Space[];
  /** Id of the space picked by hand, or empty to go by schedule. */
  space: string;
  /** When that was, as from `minutesOf`. It lasts until the next scheduled change. */
  picked_at: number;
  dismissed_suggestions: string[];
  default_browser: string;
  popup_items: PopupItem[];
  unused_browsers: string[];
  unused_apps: string[];
  popup_enabled: boolean;
  popup_keybind: Modifier;
  default_click_action: ClickAction;
  keybind_click_action: ClickAction;
  /** Such as `Ctrl+Alt+G`. Empty means off. */
  copied_link_key: string;
  next_space_key: string;
  theme: Theme;
  /** A code, or empty for the language of Windows. */
  language: string;
  updates: UpdateMode;
  paused: boolean;
  skip_redirects: boolean;
  /** Looks up where links of these services lead. */
  short_links: { enabled: boolean; sites: string[] };
  /** Says for a moment which rule opened a link. */
  notices: boolean;
  strip_params: { enabled: boolean; params: string[] };
  history: { enabled: boolean; max_entries: number };
}

export interface AppState {
  config: Config;
  stamp: string;
  recovered: string | null;
  autostart: boolean;
  registered: boolean;
  is_default: boolean;
  is_taskbar_light: boolean;
  version: string;
  update: Newer;
  /** Page to open with. */
  page: Page | null;
  /** Id of a rule to open. */
  rule: string | null;
}

/** What is known about newer versions. */
export interface Newer {
  /** Seconds since 1970, or 0. */
  checked_at: number;
  version: string | null;
  /** Markdown. */
  notes: string;
  can_install: boolean;
}

export interface Problem {
  index: number;
  message: string;
}

export interface TestResult {
  rule: number | null;
  browser: string | null;
  protocol: string | null;
  app: string | null;
  ask: boolean;
  block: boolean;
  private: boolean;
  /** Apps the popup would offer. */
  offers: string[];
  url: string;
}

/** A rule that would save picking the same thing again and again. */
export interface Suggestion {
  id: string;
  /** Empty if it is for `app`. */
  site: string;
  app: string;
  /** Empty if it is `open_app`. */
  browser: string;
  open_app: string;
  count: number;
  total: number;
}

export interface Detected {
  key: string;
  browser: Browser;
}

export interface DetectedApp {
  key: string;
  app: LinkApp;
}

/** A settings file from elsewhere. */
export interface Incoming {
  config: Config;
  /** `browser:key` and `app:key` of programs that are not on this computer. */
  missing: string[];
}

/** Links opened on one local day, such as `2026-12-26`. */
export interface HistoryDay {
  day: string;
  count: number;
}

export interface HistoryRow {
  id: number;
  time: number;
  url: string;
  app: string;
  reason: string;
  /** Id of the rule that opened it, if one did. Older entries do not say. */
  rule: string;
  target: string;
  /** Id of the space that was on, if there were several. */
  space: string;
}

/** Which links to show or to delete. */
export interface HistoryFilter {
  search: string;
  /** `null` means all of them. The name is only for showing it. */
  space: Pick<Space, 'id' | 'name'> | null;
}

/** What a key that works in every program does. */
export type KeyPurpose = 'copied_link' | 'next_space';

export type Page = 'general' | 'browsers' | 'apps' | 'popup' | 'rules' | 'history' | 'about';
