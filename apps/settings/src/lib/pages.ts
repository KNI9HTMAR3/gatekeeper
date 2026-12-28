import type { IconName } from './icons';
import type { Page } from './types';

export const PAGES: { id: Page; label: string; icon: IconName }[] = [
  { id: 'general', label: 'General', icon: 'settings' },
  { id: 'browsers', label: 'Browsers', icon: 'browsers' },
  { id: 'apps', label: 'Apps', icon: 'apps' },
  { id: 'popup', label: 'Popup', icon: 'popup' },
  { id: 'rules', label: 'Rules', icon: 'rules' },
  { id: 'history', label: 'History', icon: 'history' },
  { id: 'about', label: 'About', icon: 'about' },
];
