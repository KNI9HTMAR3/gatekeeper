// Pages that leave this browser, and their tabs.

/** What somebody chose to go to, unlike links, searches and going back. */
const BY_HAND = ['typed', 'auto_bookmark'];
/** Per tab, the page it is on its way to or has arrived at: `from` where, and
 * `at` which address. A new one takes its place as soon as the tab moves on. */
const trips = new Map();
/** Chromium loads some pages before anybody has asked for them. */
const isShown = ({ frameId, documentLifecycle }) =>
  frameId === 0 && (documentLifecycle ?? 'active') === 'active';

async function closeTabs(ids) {
  const { windowId } = await api.tabs.get(ids[0]);
  const all = await api.tabs.query({ windowId });
  // The window, and maybe the browser, would close with its last tab.
  if (all.every(({ id }) => ids.includes(id))) await api.tabs.create({ windowId });
  await api.tabs.remove(ids);
}

async function moveTabs({ tabs, wish, isMoving }) {
  const moved = [];
  let failure = null;
  for (const { id, url } of tabs) {
    try {
      if (await open(url, wish)) moved.push({ id, url });
    } catch (error) {
      failure = error;
      break;
    }
  }
  if (isMoving) {
    // Not those that show something else by now.
    const now = await Promise.all(moved.map(({ id }) => api.tabs.get(id).catch(() => null)));
    const done = moved.filter(({ url }, i) => now[i] && (now[i].url ?? url) === url);
    if (done.length) await closeTabs(done.map(({ id }) => id));
  }
  if (failure) throw failure;
}

/** Back to what the tab showed before. If that was nothing, close it. */
async function stepBack(tabId) {
  const count = { target: { tabId }, func: () => history.length, injectImmediately: true };
  // Pages that failed to load run no scripts.
  const [{ result } = {}] = await api.scripting.executeScript(count).catch(() => []);
  if (result === 1) return closeTabs([tabId]);
  await api.tabs.goBack(tabId).catch(() => closeTabs([tabId]));
}

/** Kept before anything is awaited, because the page may arrive very soon. */
function noteAddress(details) {
  if (!isShown(details)) return;
  const { tabId } = details;
  const known = trips.get(tabId)?.at;
  const from = known ?? api.tabs.get(tabId).then(({ url }) => url ?? '', () => '');
  trips.set(tabId, { from, at: known });
}

/** Use the rules for an address that was typed or came from a bookmark. */
async function checkTyped(details) {
  if (!isShown(details)) return;
  const { tabId, url, transitionType, transitionQualifiers } = details;
  const trip = { from: '', ...trips.get(tabId), at: url };
  trips.set(tabId, trip);
  if (!BY_HAND.includes(transitionType) || transitionQualifiers?.includes('forward_back')) return;
  const { typed, alone } = await settings();
  // As with links, moving around in one website never opens another browser.
  if (!typed || !isWeb(url) || isLeftAlone(url, alone)) return;
  if (websiteOf(await trip.from) === websiteOf(url)) return;
  if (!(await api.permissions.contains(NEEDS.typed))) return;
  const container = containerOf(await api.tabs.get(tabId).catch(() => null));
  const place = await ask({ type: 'belongs', url, container });
  const isStillThere = () => trips.get(tabId) === trip;
  if (!place || !isStillThere()) return;
  const isOpen = await open(url, 'rules');
  // Of a blocked website, the popup is all there should be to see.
  if ((isOpen || place.isBlocked) && isStillThere()) await stepBack(tabId);
}

const watchTyped = (details) =>
  checkTyped(details).catch((e) => console.warn(`Betterlink: ${e.message}`));

/** Only there once the user has allowed it, which may be long after the start. */
function watchAddresses() {
  if (!api.webNavigation) return;
  // Adding one again changes nothing.
  api.webNavigation.onBeforeNavigate.addListener(noteAddress);
  api.webNavigation.onCommitted.addListener(watchTyped);
}
watchAddresses();
api.tabs.onRemoved.addListener((tabId) => trips.delete(tabId));
