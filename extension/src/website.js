// The tab about the website: which rule counts, and one to choose instead.

/** Where and when a rule counts, if not always. */
function limitsOf({ spaces, isTimed }) {
  const where = spaces.length ? ` Only in ${spaces.join(', ')}.` : '';
  return where + (isTimed ? ' Only at certain times.' : '');
}

function happens({ kind, name, isPrivate }) {
  if (kind === 'block') return 'blocks it';
  if (kind === 'ask') return 'asks every time';
  return `opens it in ${name}${isPrivate ? ', in a private window' : ''}`;
}

function sentence(website, space, hasSpaces) {
  const { rule, name } = website;
  if (!rule) return `No rule yet${hasSpaces ? ` in ${space}` : ''}. Links from other programs open in ${name}.`;
  const which = rule.isOwn ? 'Your rule' : `Your rule for “${rule.condition}”`;
  const where = rule.isOwn ? '' : ' You can delete it in Betterlink.';
  return `${which} ${happens(website)}.${limitsOf(rule)}${where}`;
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
  $('now').textContent = sentence(website, state.space.name, state.spaces.length > 1);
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
    make('span', 'name', 'No rule'),
    make('span', 'end', standard),
  );
  // Rules for more than this website are changed in the settings.
  none.disabled = Boolean(rule) && !isOwn;
  const ask = place(
    'ask',
    kind === 'ask',
    { type: 'remember', url, wish: 'ask' },
    glyph('\uE9CE'),
    make('span', 'name', 'Ask every time'),
  );
  $('places').replaceChildren(none, ...places, ask);
  const above = alone.find((one) => one !== domain && isLeftAlone(url, [one]));
  $('alone').checked = isLeftAlone(url, alone);
  $('alone-hint').textContent = above
    ? `As you chose for all of ${above}`
    : 'Here, no rule moves its links or its pages';
}

async function leaveAlone(event) {
  const isWanted = event.target.checked;
  const { alone } = await settings();
  const others = alone.filter((one) => !isLeftAlone(current.url, [one]));
  await api.storage.local.set({ alone: isWanted ? [...others, websiteOf(current.url)] : others });
  await load();
}
$('alone').addEventListener('change', leaveAlone);
