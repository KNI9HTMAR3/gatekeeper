/** Sample settings for tests. */
import type { Config, Rule } from './types';

export const rule = (r: Partial<Rule>): Rule => ({ id: 'r', enabled: true, type: 'domain', browser: 'a', ...r });
export const config = (c: Partial<Config> = {}): Config => ({
  version: 2,
  browsers: {
    a: { command: 'C:\\Chrome\\chrome.exe', args: ['--profile-directory=Default'] },
    b_two: { command: 'C:/Edge/msedge.exe', args: [] },
  },
  apps: {},
  apps_found: true,
  rules: [rule({ id: '1', match: 'x.com' }), rule({ id: '2', browser: 'b_two' })],
  home: { id: 'home', name: 'Home', icon: 'home', color: 'green' },
  spaces: [],
  space: '',
  picked_at: 0,
  dismissed_suggestions: [],
  default_browser: 'a',
  popup_items: [
    { browser: 'a', shortcut: '1' },
    { browser: 'b_two', shortcut: 'b' },
  ],
  unused_browsers: [],
  unused_apps: [],
  popup_enabled: true,
  popup_keybind: 'Shift',
  default_click_action: 'rules',
  keybind_click_action: 'popup_only',
  copied_link_key: 'Ctrl+Alt+G',
  next_space_key: '',
  theme: 'dark',
  language: '',
  updates: 'ask',
  paused: false,
  skip_redirects: false,
  short_links: { enabled: false, sites: [] },
  notices: true,
  strip_params: { enabled: false, params: [] },
  history: { enabled: true, max_entries: 10 },
  ...c,
});
