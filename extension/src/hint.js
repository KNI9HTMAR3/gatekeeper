// A mark on the button in the toolbar for pages that belong somewhere else.
const MARK = '→';
const TITLE = api.runtime.getManifest().action.default_title;

function titleFor(place) {
  if (!place) return TITLE;
  return place.isBlocked ? t('Your rules block this website') : t('Your rules open this page in {0}', place.name);
}

async function mark(tab) {
  const { id: tabId, url } = tab;
  const { hint, alone } = await settings();
  const isWanted = hint && isWeb(url) && !isLeftAlone(url, alone);
  const place = isWanted ? await ask({ type: 'belongs', url, container: containerOf(tab) }).catch(() => null) : null;
  // Nothing of its own lets the mark for a failure through.
  await api.action.setBadgeText({ tabId, text: place ? MARK : null });
  await api.action.setTitle({ tabId, title: titleFor(place) });
  if (!place) return;
  await api.action.setBadgeBackgroundColor({ tabId, color: '#4cc38a' });
  await api.action.setBadgeTextColor({ tabId, color: '#08130d' });
}

/** The tab may be gone by the time there is an answer. */
const markSoon = (tab) => mark(tab).catch(() => {});

/** After something has changed that decides where pages belong. */
async function markAgain() {
  const { hint } = await settings();
  const tabs = await api.tabs.query(hint ? { active: true } : {});
  await Promise.all(tabs.map(markSoon));
}

api.tabs.onUpdated.addListener((_, change, tab) => {
  if (change.url || change.status === 'complete') markSoon(tab);
});
api.tabs.onActivated.addListener(({ tabId }) => {
  api.tabs.get(tabId).then(markSoon, () => {});
});
