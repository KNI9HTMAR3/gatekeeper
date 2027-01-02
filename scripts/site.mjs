// Makes the pages of the website in docs/ from the sources in site/.
//
//   node scripts/site.mjs           writes the pages
//   node scripts/site.mjs --check   only tells whether they are up to date
//
// Stylesheets, scripts, pictures and fonts are in docs/ itself. Texts between
// {{ and }} are looked up in site/texts.txt, which has every language side by side.
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { GUIDES, guidePage } from '../site/guides.mjs';
import { LANGUAGES, RELEASE, SITE, complete, layout } from '../site/layout.mjs';
import { newsPage } from '../site/news.mjs';

const repo = path.dirname(import.meta.dirname);
const docs = path.join(repo, 'docs');
const source = (name) => readFileSync(path.join(repo, 'site', name), 'utf8').replaceAll('\r\n', '\n');

/** One map from English per language. */
function readTexts() {
  const maps = Object.fromEntries(LANGUAGES.map(({ code }) => [code, new Map()]));
  const blocks = source('texts.txt').split(/\n{2,}/).filter((block) => block.trim() && !block.startsWith('#'));
  for (const block of blocks) {
    const lines = block.trim().split('\n');
    if (lines.length !== LANGUAGES.length) throw new Error(`Needs ${LANGUAGES.length} lines: ${lines[0]}`);
    LANGUAGES.forEach(({ code }, index) => maps[code].set(lines[0], lines[index]));
  }
  return maps;
}

const texts = readTexts();
/** What the app calls its own buttons and pages, per language. */
const names = Object.fromEntries(
  LANGUAGES.slice(1).map(({ code }) => [code, Object.assign({}, ...['native', 'settings'].map((part) => JSON.parse(readFileSync(path.join(repo, 'i18n', part, `${code}.json`), 'utf8'))))]),
);
const unknown = new Set();

function named(text, { code }) {
  if (!names[code]) return text;
  return text.replace(/<strong>([^<]+)<\/strong>/g, (_, name) => {
    if (!names[code][name]) unknown.add(name);
    return `<strong>${names[code][name] ?? name}</strong>`;
  });
}

const used = new Set();
const missing = new Set();

function translate(html, language) {
  return html.replace(/\{\{([\s\S]+?)\}\}/g, (_, text) => {
    used.add(text);
    const found = texts[language.code].get(text);
    if (found === undefined) missing.add(text);
    return named(found ?? text, language);
  });
}

const PAGES = [
  {
    path: '',
    title: '{{Betterlink: open every link in the right browser on Windows}}',
    description: '{{Betterlink is a free link router for Windows 10 and 11. Your rules decide which browser, browser profile or app opens each link, or you choose in a popup.}}',
    body: source('home.html'),
    isHome: true,
  },
  {
    path: 'compare/',
    title: '{{Betterlink compared with similar apps for Windows}}',
    description: '{{Betterlink, Browser Picker, TaBear, Hurl and BrowseRouter side by side: rules, browser profiles, popup, browser extension and more.}}',
    body: source('compare.html'),
    isWide: true,
  },
  {
    path: 'guides/',
    title: '{{Guides for opening links in the right browser}}',
    description: '{{Short guides to open links in the right browser, browser profile or app on Windows.}}',
    body: '    <h1>{{Guides}}</h1>\n    <p>{{Short answers for common wishes, step by step.}}</p>\n    [[guidelist]]\n',
  },
  ...GUIDES.map(guidePage),
  newsPage(readFileSync(path.join(repo, 'CHANGELOG.md'), 'utf8').replaceAll('\r\n', '\n'), RELEASE),
  {
    path: 'privacy/',
    title: 'Privacy policy of Betterlink',
    description: 'What the Betterlink app, its browser extension and this website do with your data.',
    body: source('privacy.html'),
    isEnglishOnly: true,
  },
  {
    path: '404.html',
    title: 'Page not found, Betterlink',
    body: '    <h1>This link goes nowhere</h1>\n    <p>There is no page at this address. It may have moved, or the address has a typo.</p>\n    <a class="button home" href="[[to:]]">Go to the start page</a>\n',
    isEnglishOnly: true,
    isHidden: true,
  },
];

const languagesOf = (page) => (page.isEnglishOnly ? LANGUAGES.slice(0, 1) : LANGUAGES);

function sitemap() {
  const entries = PAGES.filter((page) => !page.isHidden).flatMap((page) => {
    const versions = languagesOf(page);
    const others = versions.map(({ code, folder }) => `<xhtml:link rel="alternate" hreflang="${code}" href="${SITE}${folder}${page.path}"/>`);
    return versions.map(({ folder }) => `  <url><loc>${SITE}${folder}${page.path}</loc>${versions.length > 1 ? others.join('') : ''}</url>`);
  });
  return `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" xmlns:xhtml="http://www.w3.org/1999/xhtml">\n${entries.join('\n')}\n</urlset>\n`;
}

function build() {
  const files = new Map([['sitemap.xml', sitemap()]]);
  for (const page of PAGES) {
    const versions = languagesOf(page);
    for (const language of versions) {
      const html = complete(layout(page, language, versions), page, language, PAGES, (text) => translate(text, language));
      files.set(language.folder + page.path + (page.path.endsWith('.html') ? '' : 'index.html'), html);
    }
  }
  return files;
}

const files = build();
const unused = [...texts.en.keys()].filter((text) => !used.has(text));
for (const text of missing) console.error(`No translation: ${text}`);
for (const text of unused) console.error(`Not used: ${text}`);
for (const name of unknown) console.error(`Not in the app: ${name}`);
if (missing.size || unused.length || unknown.size) process.exit(1);

const now = (name) => {
  try {
    return readFileSync(path.join(docs, name), 'utf8').replaceAll('\r\n', '\n');
  } catch {
    return undefined;
  }
};
const old = [...files].filter(([name, text]) => now(name) !== text).map(([name]) => name);
const extra = readdirSync(docs, { recursive: true })
  .map((name) => name.replaceAll('\\', '/'))
  .filter((name) => name.endsWith('.html') && !files.has(name));
for (const name of extra) console.error(`No longer made, delete it: docs/${name}`);

if (process.argv.includes('--check')) {
  for (const name of old) console.error(`Out of date: docs/${name}`);
  process.exit(old.length || extra.length ? 1 : 0);
}
for (const name of old) {
  mkdirSync(path.dirname(path.join(docs, name)), { recursive: true });
  writeFileSync(path.join(docs, name), files.get(name));
}
console.log(`${files.size} files, ${old.length} written`);
