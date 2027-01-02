// Used by the background scripts and the panel.
const api = globalThis.browser ?? globalThis.chrome;

/** Every website, which the browser only allows after the user agreed. */
const ALL_SITES = { origins: ['http://*/*', 'https://*/*'] };
/** What the browser has to allow for each switch. */
const NEEDS = {
  auto: ALL_SITES,
  typed: { ...ALL_SITES, permissions: ['webNavigation'] },
  alt: ALL_SITES,
  hint: ALL_SITES,
  clean: ALL_SITES,
};
const DEFAULTS = {
  /** Rules also count for normal clicks. */
  auto: false,
  /** And for typed addresses and bookmarks. */
  typed: false,
  /** Alt and a click show the popup. */
  alt: false,
  /** Mark the button on pages that belong somewhere else. */
  hint: false,
  /** Remove what only serves to follow people around. */
  clean: false,
  /** Close tabs here once they are open somewhere else. */
  move: false,
  /** Websites to leave alone, without `www.`. */
  alone: [],
  /** Which entry in Betterlink this browser is, if it has several. */
  here: '',
};

const isWeb = (url) => /^https?:\/\//i.test(url ?? '');
const websiteOf = (url) => (isWeb(url) ? new URL(url).hostname.replace(/^www\./, '') : '');

/** Whether the user wants the website of `url`, or one above it, left alone. */
function isLeftAlone(url, alone) {
  const website = websiteOf(url);
  return alone.some((one) => website === one || website.endsWith(`.${one}`));
}

const settings = () => api.storage.local.get(DEFAULTS);

/** The container a tab is in, or nothing for an ordinary one. */
const containerOf = (tab) =>
  /^firefox-container-\d+$/.test(tab?.cookieStoreId) ? tab.cookieStoreId : '';
