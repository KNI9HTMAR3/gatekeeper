// Fills the panel. Everything in it is made anew after each change.
async function load() {
  let state;
  try {
    state = await send({ type: 'state', url: current.url, container: containerOf(current) });
    // An older Betterlink does not know what this panel needs.
    if (!state.spaces) throw new Error('missing');
  } catch (error) {
    // The other tabs need Betterlink.
    showTab($('open-tab'));
    for (const id of ['tabs', 'private', 'moving', 'copy', 'what', 'belongs', 'ask']) $(id).hidden = true;
    $('entries').replaceChildren();
    return explain(error);
  }
  const saved = await settings();
  const focused = document.activeElement?.dataset.id;
  document.documentElement.dataset.theme = state.theme;
  document.documentElement.style.setProperty('--accent', state.space.color);
  showEntries(state);
  showPlace(state.belongs, isLeftAlone(current.url, saved.alone));
  showChosen();
  showWebsite(state, saved.alone);
  showSpaces(state);
  showChoices(state.choices, saved.here);
  wantsMove.checked = saved.move;
  if (state.isPaused) say(t('Betterlink is paused, so your rules do nothing now.'));
  await showSwitches(saved);
  $('tabs').hidden = false;
  if (focused) document.querySelector(`[data-id="${CSS.escape(focused)}"]`)?.focus();
}

api.action.setBadgeText({ text: '' });
findTabs().then(() => {
  showSets();
  showChosen();
  return load();
});
