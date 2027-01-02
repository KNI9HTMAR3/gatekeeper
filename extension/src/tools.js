// Small things every tab of the panel needs.
const DOWNLOAD = 'https://github.com/KNI9HTMAR3/betterlink/releases/latest';
const $ = (id) => document.getElementById(id);

translatePage();

function make(tag, className, text = '') {
  const node = Object.assign(document.createElement(tag), { className });
  node.textContent = text;
  return node;
}

async function send(message) {
  const { value, error } = await api.runtime.sendMessage(message);
  if (error) throw new Error(error);
  return value;
}

function say(text) {
  $('note').textContent = text;
  $('note').hidden = !text;
}

function explain(error) {
  if (error.message !== 'missing') return say(error.message);
  say(`${t('This needs Betterlink 0.15 or newer on this computer.')} `);
  const link = Object.assign(make('a', '', t('Get Betterlink')), { href: DOWNLOAD, target: '_blank' });
  $('note').append(link);
}

/** The icon of a browser or app, and its first letter until that is there. */
function iconOf({ kind, key, name }) {
  const icon = make('span', 'icon', name.slice(0, 1).toUpperCase());
  send({ type: 'icon', kind, key }).then(
    (source) => source && icon.replaceChildren(Object.assign(new Image(), { src: source, alt: '' })),
    // The letter stays.
    () => {},
  );
  return icon;
}

/** A row that changes something at once. With a radio button, the arrow keys
 * would do that for everything they pass. */
function pick({ id, isChosen, onChoose }, ...content) {
  const button = Object.assign(make('button', 'pick'), { type: 'button' });
  button.dataset.id = id;
  button.ariaPressed = String(isChosen);
  button.append(...content, make('span', 'dot'));
  button.addEventListener('click', () => isChosen || onChoose());
  return button;
}

/** One of several things of which exactly one counts. */
function choice({ group, id, isChosen, onChoose }, ...content) {
  const label = make('label', 'choice');
  const box = Object.assign(make('input', ''), { type: 'radio', name: group, checked: isChosen });
  box.dataset.id = `${group} ${id}`;
  box.addEventListener('change', onChoose);
  label.append(box, ...content);
  return label;
}
