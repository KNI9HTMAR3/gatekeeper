// Texts in the language of the browser. The English text is the key. The build
// turns i18n/extension into what browsers expect, see scripts/build-extension.mjs.
const idOf = (text) => text.replace(/[^A-Za-z0-9]+/g, '_').slice(0, 100);
const translated = (text) => (globalThis.browser ?? globalThis.chrome).i18n.getMessage(idOf(text));
const LANGUAGE = translated('language code') || 'en';

const fill = (text, values) => text.replace(/\{(\d)\}/g, (place, at) => String(values[at] ?? place));

/** `{0}`, `{1}` and so on are the values. */
const t = (text, ...values) => fill(translated(text) || text, values);

/** One of several forms, `{0} tab|{0} tabs`, by what the language has for `count`. */
function many(forms, count, ...values) {
  const known = (translated(forms) || forms).split('|');
  const at = ['one', 'few', 'many'].indexOf(new Intl.PluralRules(LANGUAGE).select(count));
  return fill(known[at < 0 ? known.length - 1 : Math.min(at, known.length - 1)], [count, ...values]);
}

const listed = (names) => new Intl.ListFormat(LANGUAGE).format(names);

/** What the page itself says. */
function translatePage() {
  document.documentElement.lang = LANGUAGE;
  const nodes = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  while (nodes.nextNode()) {
    const text = nodes.currentNode.data.trim();
    if (/[A-Za-z]/.test(text)) nodes.currentNode.data = nodes.currentNode.data.replace(text, () => t(text));
  }
  for (const name of ['title', 'aria-label']) {
    for (const element of document.querySelectorAll(`[${name}]`)) element.setAttribute(name, t(element.getAttribute(name)));
  }
}
