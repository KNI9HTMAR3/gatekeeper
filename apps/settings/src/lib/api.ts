import { invoke } from '@tauri-apps/api/core';
import type { TaskbarButton } from './taskbar';
import type {
  AppState,
  Config,
  Detected,
  DetectedApp,
  HistoryDay,
  HistoryFilter,
  HistoryRow,
  Incoming,
  KeyPurpose,
  LinkApp,
  Newer,
  Problem,
  Rule,
  Suggestion,
  TestResult,
} from './types';

export interface Failure {
  kind: 'conflict' | 'other';
  message: string;
}

export function toFailure(e: unknown): Failure {
  if (typeof e === 'object' && e !== null && 'kind' in e && 'message' in e) return e as Failure;
  return { kind: 'other', message: String(e) };
}

export const api = {
  loadState: () => invoke<AppState>('load_state'),
  saveConfig: (config: Config, stamp: string) =>
    invoke<{ config: Config; stamp: string }>('save_config', { config, stamp }),
  checkRules: (rules: Rule[]) => invoke<Problem[]>('check_rules', { rules }),
  testLink: (config: Config, url: string, app: string, title: string) =>
    invoke<TestResult | null>('test_link', { config, url, app, title }),
  detectBrowsers: () => invoke<Detected[]>('detect_browsers'),
  detectApps: () => invoke<DetectedApp[]>('detect_apps'),
  checkApp: (app: LinkApp) => invoke<string | null>('check_app', { app }),
  programIcon: (command: string, link: string, args: readonly string[]) =>
    invoke<string | null>('program_icon', { command, link, args }),
  suggestions: (config: Config) => invoke<Suggestion[]>('suggestions', { config }),
  privateBrowsers: (config: Config) => invoke<string[]>('private_browsers', { config }),
  isKeyFree: (key: string, purpose: KeyPurpose) => invoke<boolean>('is_key_free', { key, purpose }),
  isKeyUseless: (purpose: KeyPurpose) => invoke<boolean>('is_key_useless', { purpose }),
  openApps: () => invoke<string[]>('open_apps'),
  openTitles: (app: string) => invoke<string[]>('open_titles', { app }),
  historyDays: (filter: HistoryFilter) => invoke<HistoryDay[]>('history_days', { filter }),
  historyPage: (filter: HistoryFilter, limit: number, offset: number) =>
    invoke<HistoryRow[]>('history_page', { filter, limit, offset }),
  historyRemove: (id: number) => invoke<void>('history_remove', { id }),
  historyRemoveDay: (day: string, filter: HistoryFilter) =>
    invoke<void>('history_remove_day', { day, filter }),
  historyReplaceHome: (id: string) => invoke<void>('history_replace_home', { id }),
  historyClear: (filter: HistoryFilter) => invoke<void>('history_clear', { filter }),
  openLink: (url: string) => invoke<void>('open_link', { url }),
  setAutostart: (enabled: boolean) => invoke<void>('set_autostart', { enabled }),
  register: () => invoke<void>('register'),
  openDefaultApps: () => invoke<void>('open_default_apps'),
  checkImport: (text: string) => invoke<Incoming>('check_import', { text }),
  exportSettings: (config: Config, name: string) =>
    invoke<string | null>('export_settings', { config, name }),
  diagnostics: () => invoke<string>('diagnostics'),
  checkUpdate: () => invoke<Newer>('check_update'),
  downloadUpdate: () => invoke<void>('download_update'),
  installUpdate: () => invoke<void>('install_update'),
  setTaskbarButtons: (buttons: TaskbarButton[]) => invoke<void>('set_taskbar_buttons', { buttons }),
  tryLink: () => invoke<void>('try_link'),
};
