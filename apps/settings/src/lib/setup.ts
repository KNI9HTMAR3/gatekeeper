/** First configuration, made from the answers of the setup. */
import type { AppState, Config, Detected, Modifier } from './types';

/** More would make the first popup hard to take in. */
const MAX_IN_POPUP = 9;

export interface Answers {
  /** Browsers to use. */
  picked: readonly Detected[];
  favourite: string;
  modifier: Modifier;
  isAlwaysAsking: boolean;
}

/** A damaged file is no first start: its settings may still be rescued. */
export const needsSetup = ({ config, recovered }: AppState): boolean =>
  !recovered && Object.keys(config.browsers).length === 0 && config.rules.length === 0;

export function withAnswers(config: Config, { picked, favourite, modifier, isAlwaysAsking }: Answers): Config {
  const ordered = [...picked.filter((d) => d.key === favourite), ...picked.filter((d) => d.key !== favourite)];
  return {
    ...config,
    browsers: { ...config.browsers, ...Object.fromEntries(ordered.map((d) => [d.key, d.browser])) },
    default_browser: ordered[0]?.key ?? config.default_browser,
    popup_items: ordered.slice(0, MAX_IN_POPUP).map((d, i) => ({ browser: d.key, shortcut: String(i + 1) })),
    popup_enabled: true,
    popup_keybind: modifier,
    default_click_action: isAlwaysAsking ? 'popup_only' : 'rules',
  };
}
