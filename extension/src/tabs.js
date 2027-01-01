// The tabs of the panel. A new one only needs its two elements in panel.html.
const tabs = [...document.querySelectorAll('[role=tab]')];

function showTab(chosen) {
  for (const tab of tabs) {
    const isChosen = tab === chosen;
    tab.ariaSelected = String(isChosen);
    tab.tabIndex = isChosen ? 0 : -1;
    document.getElementById(tab.getAttribute('aria-controls')).hidden = !isChosen;
  }
}

function pressTab(event) {
  if (event.ctrlKey || event.altKey || event.metaKey) return;
  const usable = tabs.filter((tab) => !tab.hidden);
  const at = usable.indexOf(event.target);
  const next = { ArrowLeft: at - 1, ArrowRight: at + 1, Home: 0, End: -1 }[event.key];
  if (next === undefined) return;
  event.preventDefault();
  const tab = usable.at(next % usable.length);
  showTab(tab);
  tab.focus();
}

for (const tab of tabs) {
  tab.addEventListener('click', () => showTab(tab));
  tab.addEventListener('keydown', pressTab);
}
