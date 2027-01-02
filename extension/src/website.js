// The tab about the website: which rule counts, and one to choose instead.

/** Where and when a rule counts, if not always. */
const limitsOf = ({ spaces, isTimed }) => [
  spaces.length > 0 && t('Only in {0}.', listed(spaces)),
  isTimed && t('Only at certain times.'),
];

function happens({ kind, name, isPrivate }) {
  if (kind === 'block') return t('Your rule blocks it.');
  if (kind === 'ask') return t('Your rule asks every time.');
  return isPrivate ? t('Your rule opens it in {0}, in a private window.', name) : t('Your rule opens it in {0}.', name);
}

function sentences(website, space, hasSpaces) {
  const { rule, name } = website;
  if (!rule) return [hasSpaces ? t('No rule yet in {0}.', space) : t('No rule yet.'), t('Links from other programs open in {0}.', name)];
  const origin = !rule.isOwn && t('It is for “{0}”, and you can delete it in Betterlink.', rule.condition);
  return [happens(website), ...limitsOf(rule), origin];
}

/** What can be chosen, always with what counts now. */
function placesFor({ kind, key, name, rule }, entries) {
  const known = entries.map((e) => ({ kind: e.kind, key: e.key, name: e.name }));
  const isMissing = rule && ['browser', 'app'].includes(kind) && !known.some((e) => e.kind === kind && e.key === key);
  return isMissing ? [...known, { kind, key, name }] : known;
}

async function save(message) {
  say('');
  try {
    await send(message);
  } catch (error) {
    // Nothing has changed.
    return explain(error);
  }
  await load();
}

function showWebsite(state, alone) {
  const { website } = state;
  $('website-tab').hidden = !website;
  if (!website) return;
  const { rule, kind, key, standard, domain } = website;
  const url = current.url;
  const isOwn = Boolean(rule?.isOwn);
  $('domain').textContent = domain;
  $('now').textContent = sentences(website, state.space.name, state.spaces.length > 1)
    .filter(Boolean)
    .join(/^(ja|zh)/.test(LANGUAGE) ? '' : ' ');
  const place = (id, isChosen, message, ...content) =>
    pick({ id: `place ${id}`, isChosen, onChoose: () => save(message) }, ...content);
  const glyph = (code) => make('span', 'icon glyph', code);
  const places = placesFor(website, state.entries).map((e) => {
    const wish = e.kind === 'app' ? { app: { key: e.key } } : { browser: { key: e.key, is_private: false } };
    const isChosen = Boolean(rule) && e.kind === kind && e.key === key;
    return place(`${e.kind} ${e.key}`, isChosen, { type: 'remember', url, wish }, iconOf(e), make('span', 'name', e.name));
  });
  const none = place(
    'none',
    !rule,
    { type: 'forget', key: rule?.id },
    glyph('\uE8BB'),
    make('span', 'name', t('No rule')),
    make('span', 'end', standard),
  );
  // Rules for more than this website are changed in the settings.
  none.disabled = Boolean(rule) && !isOwn;
  const ask = place(
    'ask',
    kind === 'ask',
    { type: 'remember', url, wish: 'ask' },
    glyph('\uE9CE'),
    make('span', 'name', t('Ask every time')),
  );
  $('places').replaceChildren(none, ...places, ask);
  const above = alone.find((one) => one !== domain && isLeftAlone(url, [one]));
  $('alone').checked = isLeftAlone(url, alone);
  $('alone-hint').textContent = above
    ? t('As you chose for all of {0}', above)
    : t('Here, no rule moves its links or its pages');
}

async function leaveAlone(event) {
  const isWanted = event.target.checked;
  const { alone } = await settings();
  const others = alone.filter((one) => !isLeftAlone(current.url, [one]));
  await api.storage.local.set({ alone: isWanted ? [...others, websiteOf(current.url)] : others });
  await load();
}
$('alone').addEventListener('change', leaveAlone);
