// Runs in web pages, but only after the user turned on one of the two switches.
(() => {
  const api = globalThis.browser ?? globalThis.chrome;
  /** Things in a link that do something of their own. */
  const CONTROLS = 'button, input, select, textarea, label, summary, [role="button"]';
  /** Within this time, the same link again is a double click or a key held down. */
  const REPEAT_MS = 700;
  /** Longer than Betterlink needs, short enough not to be noticed. */
  const PATIENCE_MS = 500;

  // Set by a copy that still works. One left by an older version does not.
  if (globalThis.betterlinkIsAlive?.()) return;
  const isAlive = () => Boolean(api.runtime?.id);
  globalThis.betterlinkIsAlive = isAlive;

  let options = { auto: false, alt: false, alone: [] };
  const read = () =>
    api.storage.local.get(options).then((found) => {
      options = found;
    });
  read();
  api.storage.onChanged.addListener(read);

  /** What was asked about the link the mouse button went down on. */
  const NOTHING = { link: null, url: '', answer: null };
  let pressed = NOTHING;
  let taken = { link: null, at: 0 };

  function linkOf(event) {
    const isLink = (n) => n instanceof HTMLAnchorElement || n instanceof HTMLAreaElement;
    const path = event.composedPath();
    const link = path.find(isLink);
    if (!link || !/^https?:$/.test(link.protocol)) return null;
    if (link.hasAttribute('download') || link.isContentEditable) return null;
    const inside = path.slice(0, path.indexOf(link));
    return inside.some((n) => n instanceof Element && n.matches(CONTROLS)) ? null : link;
  }

  const site = (host) => host.replace(/^www\./, '');
  /** Frames without an address of their own belong to the page around them. */
  const here = () => site(location.hostname || new URL(document.baseURI).hostname);
  /** Whether the user wants this website left alone. */
  const isLeftAlone = () =>
    options.alone.some((one) => here() === one || here().endsWith(`.${one}`));
  /** Moving around in one website never opens another browser. */
  const isElsewhere = (link) => site(link.hostname) !== here();
  const isPlain = (e) => e.button === 0 && !e.ctrlKey && !e.shiftKey && !e.metaKey;

  async function send(message) {
    const { value, error } = await api.runtime.sendMessage(message);
    if (error) throw new Error(error);
    return value;
  }
  const check = (url) => send({ type: 'check', url }).catch(() => false);
  const soon = (promise) =>
    Promise.race([promise, new Promise((done) => setTimeout(done, PATIENCE_MS, false))]);

  function press(event) {
    pressed = NOTHING;
    if (!options.auto || !event.isTrusted || !isAlive() || !isPlain(event) || event.altKey) return;
    const link = linkOf(event);
    if (!link || !isElsewhere(link) || isLeftAlone()) return;
    // Some pages swap the address for one that counts clicks right after this.
    pressed = { link, url: link.href, answer: check(link.href) };
  }

  /** Let the page and the browser do what they would have done. */
  function replay({ target, link, url }) {
    taken = { link: null, at: 0 };
    // On what was clicked, not on the link: the page may look at that.
    const again = { bubbles: true, cancelable: true, composed: true, view: window, detail: 1 };
    if (link.isConnected && target.isConnected) target.dispatchEvent(new MouseEvent('click', again));
    // A menu that closed meanwhile took its links along.
    else if (link.target === '_blank') window.open(url, '_blank', 'noopener');
    else location.assign(url);
  }

  async function hold(clicked, wish, isWanted) {
    taken = { link: clicked.link, at: Date.now() };
    if (!(await isWanted)) return replay(clicked);
    await send({ type: 'open', url: clicked.url, wish }).catch(() => replay(clicked));
  }

  function click(event) {
    // Clicks made by scripts, and those that are played again, just pass.
    if (!event.isTrusted || !isAlive() || !isPlain(event)) return;
    const isAsking = event.altKey && options.alt;
    if (!isAsking && (!options.auto || event.altKey)) return;
    const link = linkOf(event);
    if (!link) return;
    const known = pressed.link === link ? pressed : { url: link.href, answer: null };
    pressed = NOTHING;
    if (!isAsking && !known.answer && (!isElsewhere(link) || isLeftAlone())) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    if (taken.link === link && Date.now() - taken.at < REPEAT_MS) {
      taken = { link, at: Date.now() };
      return;
    }
    const clicked = { target: event.composedPath()[0], link, url: known.url };
    if (isAsking) hold(clicked, 'ask', true);
    else hold(clicked, 'rules', soon(known.answer ?? check(known.url)));
  }

  window.addEventListener('pointerdown', press, true);
  window.addEventListener('click', click, true);
})();
