// Containers, which only Firefox has.

/** Betterlink offers them as places for links. */
async function syncContainers() {
  if (!api.contextualIdentities) return;
  // Fails if the user has turned containers off.
  const found = await api.contextualIdentities.query({}).catch(() => []);
  const list = found.map(({ cookieStoreId, name }) => ({ id: cookieStoreId, name }));
  await ask({ type: 'containers', list });
}

/** Put the link of a ticket in the place of the tab that brought it. */
async function claim({ ticket }, { tab }) {
  const link = await ask({ type: 'claim', ticket });
  if (!link) throw new Error(t('This link was opened already.'));
  const { windowId, index, active } = tab;
  const place = { url: link.url, windowId, index, active };
  // Without the container if it was deleted. The link matters more.
  await api.tabs
    .create({ ...place, cookieStoreId: link.container })
    .catch(() => api.tabs.create(place));
  await api.tabs.remove(tab.id);
}

const reportContainers = () =>
  syncContainers().catch((e) => console.warn(`Betterlink: ${e.message}`));
for (const event of ['onCreated', 'onUpdated', 'onRemoved']) {
  api.contextualIdentities?.[event].addListener(reportContainers);
}
