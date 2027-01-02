// The menu on small screens, the list of languages and the button for phones.
(() => {
  const nav = document.querySelector('#nav');
  const menu = document.querySelector('.menu');
  const languages = document.querySelector('.languages');

  function setMenu(isOpen) {
    nav.classList.toggle('open', isOpen);
    menu.setAttribute('aria-expanded', `${isOpen}`);
  }
  const isMenuOpen = () => nav.classList.contains('open');

  menu.addEventListener('click', () => {
    languages?.removeAttribute('open');
    setMenu(!isMenuOpen());
  });
  languages?.addEventListener('toggle', () => languages.open && setMenu(false));
  nav.addEventListener('click', (event) => event.target.closest('a') && setMenu(false));
  document.addEventListener('click', (event) => {
    if (!event.target.closest('.top')) setMenu(false);
    if (!event.target.closest('.languages')) languages?.removeAttribute('open');
  });
  document.addEventListener('keydown', (event) => {
    if (event.key !== 'Escape') return;
    if (isMenuOpen()) menu.focus();
    if (languages?.open) languages.querySelector('summary').focus();
    setMenu(false);
    languages?.removeAttribute('open');
  });
})();

(() => {
  // An iPad says that it is a Mac, but Macs have no touch screen.
  const isPhone = /Android|iPhone|iPad|iPod/.test(navigator.userAgent) || (navigator.userAgent.includes('Mac') && navigator.maxTouchPoints > 1);
  if (!isPhone) return;
  const address = location.origin + location.pathname;

  async function copy(box, status) {
    try {
      await navigator.clipboard.writeText(address);
      status.textContent = box.dataset.copied;
    } catch {
      // Copying can be blocked. The address can then be typed on the PC.
      status.textContent = address;
    }
  }

  async function send(box, status) {
    if (!navigator.share) return copy(box, status);
    try {
      await navigator.share({ title: document.title, url: address });
    } catch (error) {
      // Closing the list of apps is not a problem.
      if (error.name !== 'AbortError') await copy(box, status);
    }
  }

  for (const box of document.querySelectorAll('.get')) {
    const [download, button, status] = ['a', 'button', 'p'].map((selector) => box.querySelector(selector));
    download.hidden = true;
    button.hidden = false;
    status.hidden = false;
    button.addEventListener('click', () => send(box, status));
  }
})();
