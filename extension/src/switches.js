// The settings that only count in this browser.
const SWITCHES = Object.keys(NEEDS);
/** Which switches the browser allows now. */
let allowed = {};

async function showSwitches(saved) {
  const isAllowed = await Promise.all(SWITCHES.map((name) => api.permissions.contains(NEEDS[name])));
  allowed = Object.fromEntries(SWITCHES.map((name, i) => [name, isAllowed[i]]));
  for (const name of SWITCHES) $(name).checked = saved[name] && allowed[name];
}

/** Only the user knows which profile this is. */
function showChoices(choices, chosen) {
  const rows = choices.map(({ key, name }) => {
    const onChoose = () => api.storage.local.set({ here: key }).then(load);
    return choice({ group: 'here', id: key, isChosen: key === chosen, onChoose }, make('span', 'name', name));
  });
  $('choices').replaceChildren(...rows);
  $('here').hidden = choices.length < 2;
  $('ask').hidden = choices.length < 2 || choices.some(({ key }) => key === chosen);
}

function toggle(name, box) {
  // Asking may close this panel, so note first what is wanted. It only counts
  // once the browser allows it. That must not turn on what was wanted earlier.
  const refused = SWITCHES.filter((other) => !allowed[other]);
  const others = Object.fromEntries(refused.map((other) => [other, false]));
  const saved = api.storage.local.set({ ...others, [name]: box.checked });
  if (!box.checked) return;
  const asked = api.permissions.request(NEEDS[name]);
  // Some browsers refuse to ask again for what is allowed already.
  asked.catch(() => api.permissions.contains(NEEDS[name])).then(async (isAllowed) => {
    await saved;
    if (!isAllowed) await api.storage.local.set({ [name]: false });
    await showSwitches(await settings());
  });
}

SWITCHES.forEach((name) => $(name).addEventListener('change', () => toggle(name, $(name))));
$('ask').addEventListener('click', () => {
  showTab($('settings-tab'));
  ($('choices').querySelector(':checked') ?? $('choices').querySelector('input'))?.focus();
});
