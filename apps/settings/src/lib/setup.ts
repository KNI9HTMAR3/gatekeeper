import { t } from './i18n';
/** First configuration, made from the answers of the setup. */
import { allSpaces, freeColor, settingsIn } from './spaces';
import type { AppState, Config, Detected, Modifier, Space } from './types';

/** More would make the first popup hard to take in. */
const MAX_IN_POPUP = 9;

export type Looks = Pick<Space, 'name' | 'icon' | 'color'>;

/** Spaces to add with one click. */
export const READY_SPACES: readonly Looks[] = [
  { name: t('Work'), icon: 'work', color: 'blue' },
  { name: t('Personal'), icon: 'person', color: 'violet' },
  { name: t('Gaming'), icon: 'game', color: 'pink' },
  { name: t('Study'), icon: 'study', color: 'orange' },
];

export interface Answers {
  /** Browsers to use. */
  picked: readonly Detected[];
  favourite: string;
  modifier: Modifier;
  isAlwaysAsking: boolean;
  /** The first space. */
  home: Looks;
  others: readonly Looks[];
}

/** Add a space that starts like the first one, which stays on. */
function withSpace(config: Config, looks: Looks): Config {
  const isTaken = allSpaces(config).some((s) => s.color === looks.color);
  const space = { ...settingsIn(config, config.home), ...looks, id: crypto.randomUUID().slice(0, 8), color: isTaken ? freeColor(config) : looks.color };
  return { ...config, spaces: [...config.spaces, space] };
}

/** A damaged file is no first start: its settings may still be rescued. */
export const needsSetup = ({ config, recovered }: AppState): boolean =>
  !recovered && Object.keys(config.browsers).length === 0 && config.rules.length === 0;

export function withAnswers(config: Config, { picked, favourite, modifier, isAlwaysAsking, home, others }: Answers): Config {
  const ordered = [...picked.filter((d) => d.key === favourite), ...picked.filter((d) => d.key !== favourite)];
  const first: Config = {
    ...config,
    home: { ...config.home, ...home, name: home.name.trim() },
    browsers: { ...config.browsers, ...Object.fromEntries(ordered.map((d) => [d.key, d.browser])) },
    default_browser: ordered[0]?.key ?? config.default_browser,
    popup_items: ordered.slice(0, MAX_IN_POPUP).map((d, i) => ({ browser: d.key, shortcut: String(i + 1) })),
    popup_enabled: true,
    popup_keybind: modifier,
    default_click_action: isAlwaysAsking ? 'popup_only' : 'rules',
  };
  return others.reduce(withSpace, first);
}
