// The first tab: open what is in this window somewhere else.
/** More at once is hardly ever meant, and hard to undo. */
const MAX_TABS = 30;
const wantsPrivate = $('private').querySelector('input');
const wantsMove = $('moving').querySelector('input');
let current = { id: 0, url: '', cookieStoreId: '' };
let sets = [];
let chosen = [];
let entries = [];

const pages = () => chosen.filter(({ url }) => isWeb(url));
/** Without permission, the browser hides the addresses of other tabs. */
const isHidden = (tab) => tab.url === undefined;

async function findTabs() {
  const [active] = await api.tabs.query({ active: true, currentWindow: true });
  const groupId = active?.groupId ?? -1;
  const [selected, group] = await Promise.all([
    api.tabs.query({ highlighted: true, currentWindow: true }),
    groupId === -1 ? [] : api.tabs.query({ groupId }),
  ]);
  current = { id: active?.id, url: active?.url ?? '', cookieStoreId: active?.cookieStoreId };
  sets = [
    { name: t('This page'), tabs: [current] },
    { name: many('{0} selected tab|{0} selected tabs', selected.length), tabs: selected, isSelection: true },
    { name: t('Group of {0}', group.length), tabs: group },
  ].filter(({ tabs }, i) => i === 0 || tabs.length > 1);
}

function showSets() {
  const [first, second] = sets;
  // Whoever selects several tabs means all of them.
  const start = second?.isSelection && !second.tabs.some(isHidden) ? second : first;
  const chip = (set) =>
    choice(
      { group: 'what', id: set.name, isChosen: set === start, onChoose: () => chooseSet(set) },
      make('span', '', set.name),
    );
  $('what').querySelectorAll('label').forEach((label) => label.remove());
  $('what').append(...sets.map(chip));
  $('what').hidden = sets.length < 2;
  chosen = start.tabs;
}

async function chooseSet(set) {
  // This has to be asked right away, or the browser refuses.
  if (set.tabs.some(isHidden) && !(await api.permissions.request({ permissions: ['tabs'] }))) {
    $('what').querySelector('input').checked = true;
    chosen = sets[0].tabs;
    return showChosen();
  }
  if (set.tabs.some(isHidden)) {
    await findTabs();
    set = sets.find(({ name }) => name === set.name) ?? sets[0];
  }
  chosen = set.tabs;
  showChosen();
}

function showChosen() {
  const found = pages();
  const isMany = chosen.length > 1;
  $('copy').hidden = isMany || !found.length;
  $('moving').hidden = !found.length;
  $('private').hidden = !found.length || !entries.some((e) => e.canBePrivate);
  entries.forEach((e) => (e.button.disabled = !canOpen(e)));
  $('belongs').hidden = isMany || !$('belongs').textContent.trim() || !$('belongs').dataset.isTrue;
  if (isMany) {
    $('host').textContent = many('{0} page|{0} pages', found.length);
    $('rest').textContent =
      found.length > MAX_TABS
        ? t('Choose at most {0} at once', MAX_TABS)
        : [...new Set(found.map(({ url }) => websiteOf(url)))].join(', ');
    return;
  }
  if (!found.length) {
    $('rest').textContent = t('Only web pages can be opened somewhere else.');
    return;
  }
  const { host, pathname, search } = new URL(found[0].url);
  $('host').textContent = host;
  $('rest').textContent = pathname === '/' && !search ? '' : pathname + search;
}

/** A private window of this same browser is somewhere else, too. */
function canOpen(entry) {
  const count = pages().length;
  // Apps only know what to do with the page they were offered for.
  if (!count || count > MAX_TABS || (chosen.length > 1 && entry.kind === 'app')) return false;
  return wantsPrivate.checked ? entry.canBePrivate : !entry.isHere;
}

async function move(wish, isMoving) {
  const tabs = pages().map(({ id, url }) => ({ id, url }));
  try {
    await send({ type: 'move', tabs, wish, isMoving });
    window.close();
  } catch (error) {
    explain(error);
  }
}

function openIn({ kind, key }) {
  const isPrivate = wantsPrivate.checked;
  move(kind === 'app' ? { app: { key } } : { browser: { key, is_private: isPrivate } }, wantsMove.checked);
}

function row(entry) {
  const button = Object.assign(make('button', ''), { type: 'button' });
  button.dataset.id = `open ${entry.kind} ${entry.key}`;
  const end = entry.isHere
    ? make('span', 'end', t('This browser'))
    : make(entry.shortcut ? 'kbd' : 'span', '', entry.shortcut ?? '');
  button.append(iconOf(entry), make('span', 'name', entry.name), end);
  button.addEventListener('click', () => openIn(entry));
  const item = make('li', '');
  item.append(button);
  return { ...entry, button, item };
}

/** Say so if a rule wants the page somewhere else. */
function showPlace(place, isAlone) {
  const callout = $('belongs');
  callout.dataset.isTrue = place && !isAlone ? 'yes' : '';
  if (!place) return;
  const [text, button] = callout.children;
  if (place.isBlocked) text.textContent = t('Your rules block this website');
  else {
    const [before, after] = t('Your rules open this in {0}').split('{0}');
    text.replaceChildren(before, make('strong', '', place.name), after);
  }
  button.hidden = place.isBlocked;
}

function showEntries(state) {
  entries = state.entries.map(row);
  $('entries').replaceChildren(...entries.map((e) => e.item));
}

function pressInList(event) {
  if (event.ctrlKey || event.altKey || event.metaKey || $('open').hidden) return;
  const usable = entries.filter((e) => !e.button.disabled);
  const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
  if (step && usable.length && event.target.name !== 'what') {
    event.preventDefault();
    const at = usable.findIndex((e) => e.button === document.activeElement);
    const next = at < 0 && step < 0 ? usable.length - 1 : (at + step + usable.length) % usable.length;
    return usable[next].button.focus();
  }
  const entry = usable.find((e) => e.shortcut && e.shortcut.toLowerCase() === event.key.toLowerCase());
  if (entry) openIn(entry);
}

wantsPrivate.addEventListener('change', showChosen);
wantsMove.addEventListener('change', () => api.storage.local.set({ move: wantsMove.checked }));
$('belongs').querySelector('button').addEventListener('click', () => move('rules', true));
$('copy').addEventListener('click', async () => {
  try {
    await send({ type: 'copy', url: current.url });
    const [icon, label] = [$('copy').textContent, $('copy').title];
    Object.assign($('copy'), { textContent: '\uE73E', title: t('Copied'), ariaLabel: t('Copied'), disabled: true });
    setTimeout(() => Object.assign($('copy'), { textContent: icon, title: label, ariaLabel: label, disabled: false }), 1500);
  } catch (error) {
    explain(error);
  }
});
document.addEventListener('keydown', pressInList);
