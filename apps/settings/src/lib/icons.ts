import browsers from '../../../../assets/browsers.svg?raw';
import copy from '../../../../assets/copy.svg?raw';
import gatekeeper from '../../../../assets/gatekeeper.svg?raw';
import history from '../../../../assets/history.svg?raw';
import open from '../../../../assets/open.svg?raw';
import popup from '../../../../assets/popup.svg?raw';
import rules from '../../../../assets/rules.svg?raw';
import settings from '../../../../assets/settings.svg?raw';

const line = (body: string) =>
  `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">${body}</svg>`;

/** Files we ship ourselves, so inserting them as markup is safe. */
const tinted = (svg: string) =>
  svg.slice(svg.indexOf('<svg')).replace('<svg', '<svg fill="currentColor"').replace(/ fill="#e3e3e3"/, '');

export const icons = {
  browsers: tinted(browsers),
  copy: tinted(copy),
  gatekeeper: tinted(gatekeeper),
  history: tinted(history),
  open: tinted(open),
  popup: tinted(popup),
  rules: tinted(rules),
  settings: tinted(settings),
  apps: line('<rect x="4" y="4" width="16" height="16" rx="4"/><path d="M9.5 14.5l5-5M10.5 9.5h4v4"/>'),
  sidebar: line('<rect x="3.5" y="5" width="17" height="14" rx="3"/><path d="M9.5 5v14"/>'),
  pause: line('<path d="M9 6v12M15 6v12"/>'),
  plus: line('<path d="M12 5v14M5 12h14"/>'),
  check: line('<path d="M5 12.5l4.5 4.5L19 7.5"/>'),
  close: line('<path d="M6 6l12 12M18 6L6 18"/>'),
  minimize: line('<path d="M6 12h12"/>'),
  maximize: line('<rect x="6" y="6" width="12" height="12" rx="1.5"/>'),
  grip: line('<path d="M9 6h.01M9 12h.01M9 18h.01M15 6h.01M15 12h.01M15 18h.01" stroke-width="2.5"/>'),
  edit: line('<path d="M4 20l1-4L16 5l3 3L8 19l-4 1z"/>'),
  trash: line('<path d="M5 7h14M10 7V5h4v2M7 7l1 12h8l1-12"/>'),
  update: line('<path d="M12 4v11M7.5 10.5L12 15l4.5-4.5M5 19.5h14"/>'),
  about: line('<circle cx="12" cy="12" r="8.5"/><path d="M12 11v5M12 8h.01"/>'),
  spaces: line('<rect x="4" y="8.5" width="11.5" height="11.5" rx="3"/><path d="M8.5 5.5V5a1.5 1.5 0 0 1 1.5-1.5h8A2.5 2.5 0 0 1 20.5 6v8a1.5 1.5 0 0 1-1.5 1.5h-.5"/>'),
  chevron: line('<path d="M7 10l5 5 5-5"/>'),
  upDown: line('<path d="M8 9.5l4-4 4 4M8 14.5l4 4 4-4"/>'),
  clock: line('<circle cx="12" cy="12" r="8.5"/><path d="M12 7v5l3.5 2"/>'),
  private: line('<circle cx="7.5" cy="15.5" r="3"/><circle cx="16.5" cy="15.5" r="3"/><path d="M10.5 15c1-.7 2-.7 3 0M3.5 10h17M6.5 10l1.3-4.5h8.4L17.5 10"/>'),
  block: line('<circle cx="12" cy="12" r="8.5"/><path d="M6.2 6.2l11.6 11.6"/>'),
  search: line('<circle cx="11" cy="11" r="6"/><path d="M20 20l-4.5-4.5"/>'),
  star: line('<path d="M12 4l2.5 5.2 5.5.8-4 4 1 5.6-5-2.7-5 2.7 1-5.6-4-4 5.5-.8z"/>'),
};
export type IconName = keyof typeof icons;
