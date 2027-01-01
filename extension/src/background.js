// Brings everything together: the menu, the shortcut, and messages from pages and
// the panel. Firefox loads the other scripts by itself.
if (typeof importScripts === 'function') {
  importScripts('shared.js', 'betterlink.js', 'moving.js', 'hint.js', 'cleaning.js');
}

const CLICKS = {
  id: 'clicks',
  js: ['clicks.js'],
  matches: ALL_SITES.origins,
  allFrames: true,
  matchOriginAsFallback: true,
  runAt: 'document_start',
};

/** For the menu and the shortcut, which have no place of their own for errors. */
async function choose(url) {
  try {
    await open(url, 'ask');
    await api.action.setBadgeText({ text: '' });
  } catch (error) {
    console.warn(`Betterlink: ${error.message}`);
    await api.action.setBadgeBackgroundColor({ color: '#d64545' });
    await api.action.setBadgeText({ text: '!' });
  }
}

let syncing = Promise.resolve();
/** Do exactly what is wanted and allowed. */
function sync() {
  watchAddresses();
  for (const run of [syncClicks, syncCleaning, markAgain]) {
    syncing = syncing.then(run).catch((e) => console.warn(`Betterlink: ${e.message}`));
  }
  return syncing;
}

async function syncClicks() {
  const { auto, alt, typed, hint } = await settings();
  const isWanted = (auto || alt) && (await api.permissions.contains(ALL_SITES));
  const isOn = (await api.scripting.getRegisteredContentScripts({ ids: [CLICKS.id] })).length > 0;
  if (!isWanted) {
    if (isOn) await api.scripting.unregisterContentScripts({ ids: [CLICKS.id] });
    return rest(typed || hint);
  }
  if (!isOn) await api.scripting.registerContentScripts([CLICKS]);
  if (auto) connect();
  rest(auto || typed || hint);
  // Pages that are open already. The script ignores a second copy of itself.
  const tabs = await api.tabs.query({ url: ALL_SITES.origins });
  const add = ({ id }) =>
    api.scripting.executeScript({ target: { tabId: id, allFrames: true }, files: CLICKS.js });
  // Some pages, such as the browser's own store, never allow it.
  await Promise.allSettled(tabs.map(add));
}

api.runtime.onInstalled.addListener(() => {
  const add = (id, title, contexts) =>
    api.contextMenus.create({ id, title, contexts });
  api.contextMenus.removeAll().then(() => {
    add('link', 'Open link somewhere else…', ['link']);
    add('page', 'Open this page somewhere else…', ['page']);
  });
  sync();
});
api.runtime.onStartup.addListener(sync);
api.permissions.onAdded.addListener(sync);
api.permissions.onRemoved.addListener(sync);
api.storage.onChanged.addListener(sync);

api.contextMenus.onClicked.addListener(({ menuItemId, linkUrl, pageUrl }) => {
  choose(menuItemId === 'link' ? linkUrl : pageUrl);
});
api.commands.onCommand.addListener(async (command, tab) => {
  if (command !== 'send-page') return;
  const [current] = tab?.url ? [tab] : await api.tabs.query({ active: true, currentWindow: true });
  choose(current?.url);
});

/** Pages that were open keep the script after the user took the permission back. */
async function ifAllowed(run) {
  if (await api.permissions.contains(ALL_SITES)) return run();
  throw new Error('not allowed');
}

/** Pages can only ask about links and open them, never see what there is. */
const FROM_PAGES = {
  check: ({ url }, { tab }) =>
    ifAllowed(async () => {
      // Frames cannot see which page they are in.
      if (isLeftAlone(tab?.url, (await settings()).alone)) return false;
      return ask({ type: 'check', url });
    }),
  open: ({ url, wish }) => ifAllowed(() => open(url, wish === 'rules' ? 'rules' : 'ask')),
};
/** Pages may belong somewhere else afterwards. */
async function change(message) {
  await ask(message);
  await markAgain();
}
const FROM_PANEL = {
  state: ({ url }) => {
    // The list in Betterlink may have changed.
    syncCleaning().catch((e) => console.warn(`Betterlink: ${e.message}`));
    return ask({ type: 'state', url });
  },
  icon: ({ kind, key }) => ask({ type: 'icon', kind, key }),
  move: moveTabs,
  copy: ({ url }) => ask({ type: 'copy', url }),
  remember: ({ url, wish }) => change({ type: 'remember', url, wish }),
  forget: ({ key }) => change({ type: 'forget', key }),
  space: ({ key }) => change({ type: 'space', key }),
};

api.runtime.onMessage.addListener((message, sender, reply) => {
  if (sender.id !== api.runtime.id) return;
  const isPanel = sender.url?.startsWith(api.runtime.getURL(''));
  const run = (isPanel ? FROM_PANEL : FROM_PAGES)[message.type];
  if (!run) return;
  run(message, sender).then(
    (value) => reply({ value }),
    (error) => reply({ error: error.message }),
  );
  return true;
});
