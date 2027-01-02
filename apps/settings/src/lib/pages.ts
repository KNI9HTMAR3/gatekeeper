import { t } from './i18n';
import type { IconName } from './icons';
import type { Page } from './types';

export const PAGES: { id: Page; label: string; icon: IconName }[] = [
  { id: 'general', label: t('General'), icon: 'settings' },
  { id: 'browsers', label: t('Browsers'), icon: 'browsers' },
  { id: 'apps', label: t('Apps'), icon: 'apps' },
  { id: 'popup', label: t('Popup'), icon: 'popup' },
  { id: 'rules', label: t('Rules'), icon: 'rules' },
  { id: 'history', label: t('History'), icon: 'history' },
  { id: 'about', label: t('About'), icon: 'about' },
];
