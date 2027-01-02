// The space switcher and the extension's panel, to try out.
(() => {
  const picker = document.querySelector('.picker');
  const buttons = [...picker.querySelectorAll('button')];
  const pick = (button) => {
    picker.dataset.space = button.dataset.id;
    for (const other of buttons) {
      other.setAttribute('aria-pressed', `${other === button}`);
      document.getElementById(other.getAttribute('aria-controls')).hidden = other !== button;
    }
  };
  for (const button of buttons) button.addEventListener('click', () => pick(button));
})();

(() => {
  const panel = document.querySelector('.panel');
  const opener = document.querySelector('.badge-button');
  const tabs = [...panel.querySelectorAll('[role="tab"]')];
  const done = panel.querySelector('.done');
  const isOn = (name) => panel.querySelector(`[data-switch="${name}"]`).getAttribute('aria-checked') === 'true';

  function showTab(tab) {
    for (const other of tabs) {
      other.setAttribute('aria-selected', `${other === tab}`);
      other.tabIndex = other === tab ? 0 : -1;
      document.getElementById(other.getAttribute('aria-controls')).hidden = other !== tab;
    }
    done.textContent = '';
  }

  function choose(button) {
    const { pick, name } = button.dataset;
    for (const other of panel.querySelectorAll(`[data-pick="${pick}"]`)) other.setAttribute('aria-pressed', `${other === button}`);
    if (pick === 'site') {
      panel.querySelector('.now').textContent = name ? `Your rule opens it in ${name}` : 'No rule, so it stays where you open it';
      const callout = panel.querySelector('.callout');
      // This page is open in Personal, so a rule for that has nothing to move.
      callout.hidden = !name || name === 'Personal';
      callout.firstElementChild.textContent = `Your rules open this in ${name}`;
      callout.lastElementChild.dataset.open = name;
    } else {
      done.textContent = `${name} is on. Its rules count now`;
    }
  }

  function open(name) {
    const how = isOn('private') ? ', in a private window' : '';
    done.textContent = `The page opens in ${name}${how}${isOn('close') ? ', and closes here' : ''}`;
  }

  panel.addEventListener('click', (event) => {
    const button = event.target.closest('button');
    if (!button) return;
    if (button.matches('[role="tab"]')) showTab(button);
    else if (button.matches('[role="switch"]')) button.setAttribute('aria-checked', `${button.getAttribute('aria-checked') !== 'true'}`);
    else if (button.dataset.pick) choose(button);
    else open(button.dataset.open);
  });
  panel.querySelector('.tabs').addEventListener('keydown', (event) => {
    const step = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
    if (!step) return;
    const next = tabs[(tabs.indexOf(event.target) + step + tabs.length) % tabs.length];
    showTab(next);
    next.focus();
  });
  opener.addEventListener('click', () => {
    panel.hidden = !panel.hidden;
    opener.setAttribute('aria-expanded', `${!panel.hidden}`);
  });
})();
