// Light or dark: as the computer is set, until the visitor picks the other one.
(() => {
  const COLORS = { light: '#ffffff', dark: '#0e1013' };
  const root = document.documentElement;
  // Lets the styles fold the menu, which needs a script to open it again.
  root.classList.add('js');
  const system = matchMedia('(prefers-color-scheme: dark)');

  const ofSystem = () => (system.matches ? 'dark' : 'light');
  const read = () => {
    try {
      return localStorage.getItem('theme');
    } catch {
      return null; // Storage can be blocked. The page then follows the computer.
    }
  };
  const write = (theme) => {
    try {
      if (theme === ofSystem()) localStorage.removeItem('theme');
      else localStorage.setItem('theme', theme);
    } catch {
      // The choice then lasts until the page is closed.
    }
  };

  function show(theme) {
    root.dataset.theme = theme;
    for (const meta of document.querySelectorAll('meta[name="theme-color"]')) meta.content = COLORS[theme];
  }

  // Before the page is drawn, so that it does not flash in the other colours.
  const saved = read();
  show(Object.hasOwn(COLORS, saved ?? '') ? saved : ofSystem());
  system.addEventListener('change', () => Object.hasOwn(COLORS, read() ?? '') || show(ofSystem()));

  document.addEventListener('DOMContentLoaded', () => {
    const button = document.querySelector('.theme');
    button.hidden = false;
    button.addEventListener('click', () => {
      const next = root.dataset.theme === 'dark' ? 'light' : 'dark';
      write(next);
      show(next);
    });
  });
})();
