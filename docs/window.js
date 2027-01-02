// Small working copies of the app's rules page, popup and history.
// The diagram at the top uses the same rules, see flow.js.
const count = (number) => `${number} ${number === 1 ? 'link' : 'links'}`;

const rulesPage = (() => {
  const page = document.querySelector('.rules-page');
  const list = page.querySelector('.list');
  const [url, source, result] = ['.url', '.source', '.result'].map((selector) => page.querySelector(selector));
  const [add, editor, problem] = ['.add', '.editor', '.problem'].map((selector) => page.querySelector(selector));
  const rows = () => [...list.children];
  const listeners = [];
  // The history below belongs to the rules that the page starts with.
  let hasHistory = true;

  const hostOf = (text) => {
    try {
      return new URL(/^[a-z][a-z0-9+.-]*:\/\//i.test(text) ? text : `https://${text}`).hostname.replace(/^www\./, '');
    } catch {
      return '';
    }
  };

  function fits(row, host, from) {
    const { kind, match } = row.dataset;
    if (row.querySelector('.toggle').getAttribute('aria-checked') !== 'true') return false;
    if (kind === 'app') return from === match.toLowerCase();
    return host === match || host.endsWith(`.${match}`);
  }

  /** The first rule that fits a link, as in the app. */
  function find(link, app) {
    const host = hostOf(link.trim());
    const from = app.trim().toLowerCase().replace(/\.exe$/, '');
    return host ? rows().find((row) => fits(row, host, from)) : undefined;
  }

  function showResult(host, row) {
    if (!host) {
      result.textContent = url.value.trim() ? 'This is not a link' : '';
      return;
    }
    const place = row?.querySelector('.place') ?? document.querySelector('.to [data-id="personal"]');
    const name = document.createElement('strong');
    name.textContent = row ? place.textContent : 'Personal';
    const isPrivate = row?.dataset.to === 'private';
    const reason = row ? `because of rule ${rows().indexOf(row) + 1}` : 'because no rule matches';
    result.replaceChildren('Opens in', place.querySelector('img').cloneNode(), name, `${isPrivate ? 'in a private window ' : ''}${reason}`);
  }

  /** Numbers, the tested link and the history follow every change. */
  function update() {
    const host = hostOf(url.value.trim());
    const match = find(url.value, source.value);
    rows().forEach((row, index) => {
      row.querySelector('.number').textContent = index + 1;
      row.classList.toggle('live', row === match);
    });
    showResult(host, match);
    if (!hasHistory) return;
    for (const chip of document.querySelectorAll('.chip')) {
      const index = rows().findIndex((row) => row.dataset.id === chip.dataset.rule);
      chip.textContent = index < 0 ? 'Deleted rule' : `Rule ${index + 1}`;
    }
  }

  const tellChange = (added) => listeners.forEach((listener) => listener(added));

  function move(row, offset) {
    const target = rows()[rows().indexOf(row) + offset];
    if (!target) return;
    if (offset < 0) target.before(row);
    else target.after(row);
    row.querySelector('.grip').focus();
    update();
    tellChange();
  }

  function drag(row, grip, start) {
    grip.setPointerCapture(start.pointerId);
    row.classList.add('moving');
    const onMove = (event) => {
      const over = rows().find((other) => {
        const box = other.getBoundingClientRect();
        return other !== row && event.clientY > box.top + box.height / 4 && event.clientY < box.bottom - box.height / 4;
      });
      if (!over) return;
      if (rows().indexOf(over) < rows().indexOf(row)) over.before(row);
      else over.after(row);
      // Moving it in the page ends the capture.
      grip.setPointerCapture(event.pointerId);
      update();
    };
    const onEnd = () => {
      row.classList.remove('moving');
      tellChange();
      grip.removeEventListener('pointermove', onMove);
      grip.removeEventListener('pointerup', onEnd);
      grip.removeEventListener('pointercancel', onEnd);
    };
    grip.addEventListener('pointermove', onMove);
    grip.addEventListener('pointerup', onEnd);
    grip.addEventListener('pointercancel', onEnd);
  }

  function label(row, match) {
    row.querySelector('.grip').setAttribute('aria-label', `Move the rule for ${match}. Use the arrow keys.`);
    row.querySelector('.toggle').setAttribute('aria-label', `Use the rule for ${match}`);
    row.querySelector('.delete').setAttribute('aria-label', `Delete the rule for ${match}`);
  }

  function setEditor(isOpen) {
    editor.hidden = !isOpen;
    problem.textContent = '';
    add.setAttribute('aria-expanded', `${isOpen}`);
    if (isOpen) editor.elements.site.focus();
  }

  const PLACES = { work: ['Work', 'edge'], personal: ['Personal', 'chrome'], brave: ['Brave', 'brave'], private: ['Brave', 'brave'], steam: ['Steam', 'steam'], spotify: ['Spotify', 'spotify'] };
  const template = list.firstElementChild.cloneNode(true);
  const privateNote = list.querySelector('.what small').cloneNode(true);

  function makeRow({ id, kind, match, to }) {
    const row = template.cloneNode(true);
    const [name, icon] = PLACES[to];
    const image = row.querySelector('.place img');
    Object.assign(row.dataset, { id: id ?? match, kind, match, to });
    row.querySelector('.match').textContent = match;
    row.querySelector('.match').className = `match ${kind}`;
    image.src = image.src.replace(/[^/]+$/, `${icon}.webp`);
    row.querySelector('.place').replaceChildren(image, name);
    if (to === 'private') row.querySelector('.what').append(privateNote.cloneNode(true));
    label(row, match);
    return row;
  }

  /** Other rules in place of these, with a link that one of them fits. */
  function load(rules, example, isOwn) {
    hasHistory = isOwn;
    list.replaceChildren(...rules.map(makeRow));
    setEditor(false);
    url.value = example.url;
    source.value = example.app;
    update();
    listeners.forEach((listener) => listener('', true));
  }

  function addRule() {
    const match = hostOf(editor.elements.site.value.trim());
    if (!match.includes('.')) {
      problem.textContent = 'Type a website, such as github.com';
      return;
    }
    if (rows().some((row) => row.dataset.match === match)) {
      problem.textContent = `You already have a rule for ${match}`;
      return;
    }
    const picked = editor.querySelector('input:checked');
    // On top, as in the app.
    list.prepend(makeRow({ kind: 'site', match, to: picked.value === 'private' ? 'brave' : picked.value }));
    editor.reset();
    setEditor(false);
    add.focus();
    url.value = match;
    source.value = '';
    update();
    tellChange(match);
  }

  list.addEventListener('click', (event) => {
    const button = event.target.closest('button');
    const row = button?.closest('li');
    if (button?.matches('.toggle')) {
      button.setAttribute('aria-checked', `${button.getAttribute('aria-checked') !== 'true'}`);
    } else if (button?.matches('.delete')) {
      const next = row.nextElementSibling ?? row.previousElementSibling;
      row.remove();
      (next?.querySelector('.delete') ?? add).focus();
    }
    update();
    tellChange();
  });
  list.addEventListener('keydown', (event) => {
    const offset = { ArrowUp: -1, ArrowDown: 1 }[event.key];
    if (!offset || !event.target.matches('.grip')) return;
    event.preventDefault();
    move(event.target.closest('li'), offset);
  });
  list.addEventListener('pointerdown', (event) => {
    const grip = event.target.closest('.grip');
    if (grip) drag(grip.closest('li'), grip, event);
  });
  url.addEventListener('input', update);
  source.addEventListener('input', update);
  add.addEventListener('click', () => setEditor(editor.hidden));
  editor.addEventListener('submit', (event) => {
    event.preventDefault();
    addRule();
  });
  editor.addEventListener('keydown', (event) => {
    if (event.key !== 'Escape') return;
    setEditor(false);
    add.focus();
  });
  for (const example of document.querySelectorAll('.try button')) {
    example.addEventListener('click', () => {
      url.value = example.dataset.url;
      source.value = example.dataset.app;
      update();
    });
  }
  update();
  return { find, load, rules: () => rows().map((row) => ({ ...row.dataset })), onChange: (listener) => listeners.push(listener) };
})();

(() => {
  const popup = document.querySelector('.popup');
  const said = document.querySelector('.said');
  const choices = [...popup.querySelectorAll('.choices button')];
  const action = (name) => popup.querySelector(`[data-do="${name}"]`);
  const isOn = (name) => action(name).getAttribute('aria-pressed') === 'true';
  const set = (name, value) => action(name).setAttribute('aria-pressed', `${value}`);

  function toggle(name) {
    const value = !isOn(name);
    // A choice is remembered for the site or for the app, not for both.
    if (name === 'site') set('app', false);
    if (name === 'app') set('site', false);
    set(name, value);
    if (name !== 'qr') return;
    popup.querySelector('.qr').hidden = !value;
    popup.querySelector('.choices').hidden = value;
  }

  function choose({ dataset: { name } }) {
    const isPrivate = isOn('private') && name !== 'Steam';
    const always = ['site', 'app'].find(isOn);
    const { opens, private: inPrivate } = said.dataset;
    said.textContent = [opens.replace('%1', name), isPrivate && inPrivate, always && said.dataset[always]].filter(Boolean).join(' ');
    for (const mode of ['site', 'app', 'private']) set(mode, false);
  }

  function run(name) {
    if (name === 'copy') said.textContent = said.dataset.copy;
    else toggle(name);
  }

  popup.addEventListener('click', (event) => {
    const button = event.target.closest('button');
    if (button?.dataset.do) run(button.dataset.do);
    else if (button) choose(button);
  });
  popup.addEventListener('keydown', (event) => {
    if (event.altKey || event.metaKey) return;
    const key = event.key.toUpperCase();
    const command = event.ctrlKey && { P: 'private', Q: 'qr', C: 'copy' }[key];
    const choice = !event.ctrlKey && !popup.querySelector('.choices').hidden && choices.find((button) => button.dataset.key === key);
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (command) run(command);
    else if (choice) choose(choice);
    else if (step) {
      const at = choices.indexOf(document.activeElement);
      choices[(at + step + choices.length) % choices.length].focus();
    } else return;
    event.preventDefault();
  });
})();

(() => {
  const page = document.querySelector('.history-page');
  const entries = [...page.querySelectorAll('.log li')];
  const [filter, total, empty, day] = ['.filter', '.total', '.empty', '.day'].map((selector) => page.querySelector(selector));
  let isCleared = false;

  function update() {
    const words = filter.value.trim().toLowerCase();
    for (const entry of entries) entry.hidden = isCleared || !entry.textContent.toLowerCase().includes(words);
    const shown = entries.filter((entry) => !entry.hidden).length;
    total.textContent = count(isCleared ? 0 : entries.length);
    page.querySelector('.count').textContent = count(shown);
    day.hidden = shown === 0;
    empty.hidden = shown > 0;
    empty.firstElementChild.textContent = isCleared ? 'The history is empty.' : 'Nothing found.';
  }

  filter.addEventListener('input', update);
  page.querySelector('.clear').addEventListener('click', () => {
    isCleared = true;
    update();
    page.querySelector('.again').focus();
  });
  page.querySelector('.again').addEventListener('click', () => {
    isCleared = false;
    filter.value = '';
    update();
    filter.focus();
  });
})();
