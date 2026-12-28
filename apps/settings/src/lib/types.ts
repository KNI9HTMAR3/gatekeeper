/** Mirrors `gatekeeper_core::config`. Unknown fields must survive a round trip. */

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
  domain?: string;
  browser: string;
  protocol?: string;
  /** Opens in this app instead of `browser`. */
  open_app?: string;
  /** Shows the popup instead of opening `browser`. */
  ask?: boolean;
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
  default_browser: string;
  popup_items: PopupItem[];
  popup_enabled: boolean;
  popup_keybind: Modifier;
  default_click_action: ClickAction;
  keybind_click_action: ClickAction;
  theme: Theme;
  updates: UpdateMode;
  paused: boolean;
  skip_redirects: boolean;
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
  version: string;
  update: Newer;
  /** Page to open with. */
  page: Page | null;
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
  /** Apps the popup would offer. */
  offers: string[];
  url: string;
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
  target: string;
}

export type Page = 'general' | 'browsers' | 'apps' | 'popup' | 'rules' | 'history' | 'about';
