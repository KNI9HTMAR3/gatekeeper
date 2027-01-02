// What all pages of the website share: the head, the top and the bottom.
import { frame, github, logoSymbol, socialIcons, themeIcons } from './drawings.mjs';
import { GUIDES } from './guides.mjs';

export const SITE = 'https://betterlink.click/';
/** The published version that the site offers. Change it when the next one is released. */
export const RELEASE = '0.15.0';
/** Same order as the lines in texts.txt. */
export const LANGUAGES = [
  { code: 'en', folder: '', name: 'English', locale: 'en_GB' },
  { code: 'de', folder: 'de/', name: 'Deutsch', locale: 'de_DE' },
  { code: 'es', folder: 'es/', name: 'Español', locale: 'es_ES' },
  { code: 'fr', folder: 'fr/', name: 'Français', locale: 'fr_FR' },
  { code: 'it', folder: 'it/', name: 'Italiano', locale: 'it_IT' },
  { code: 'nl', folder: 'nl/', name: 'Nederlands', locale: 'nl_NL' },
  { code: 'pl', folder: 'pl/', name: 'Polski', locale: 'pl_PL' },
  { code: 'pt-BR', folder: 'pt-br/', name: 'Português (Brasil)', locale: 'pt_BR' },
  { code: 'tr', folder: 'tr/', name: 'Türkçe', locale: 'tr_TR' },
  { code: 'ru', folder: 'ru/', name: 'Русский', locale: 'ru_RU' },
  { code: 'uk', folder: 'uk/', name: 'Українська', locale: 'uk_UA' },
  { code: 'ja', folder: 'ja/', name: '日本語', locale: 'ja_JP' },
  { code: 'zh-Hans', folder: 'zh-hans/', name: '简体中文', locale: 'zh_CN' },
];

const GITHUB = 'https://github.com/KNI9HTMAR3/betterlink';
const SOCIALS = [
  { name: 'Discord', address: 'https://discord.gg/rx8yRjvR7p', drawing: socialIcons.discord },
  { name: 'Facebook', address: 'https://www.facebook.com/Betterlink', drawing: socialIcons.facebook },
  { name: 'Instagram', address: 'https://www.instagram.com/Betterlinkclick', drawing: socialIcons.instagram },
  { name: 'X', address: 'https://x.com/Betterlinkclick', drawing: socialIcons.x },
];
const DOWNLOAD = `${GITHUB}/releases/download/v${RELEASE}/Betterlink-Setup-${RELEASE}.exe`;
const CSP = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; font-src 'self'; base-uri 'none'; form-action 'none'";

const icon = (drawing) => `<svg class="icon" viewBox="0 0 24 24" aria-hidden="true">${drawing}</svg>`;
const GLOBE = icon('<circle cx="12" cy="12" r="8.5"/><path d="M3.5 12h17M12 3.500c5 5 5 12 0 17c-5-5-5-12 0-17z"/>');
const BARS = icon('<path d="M4.500 8h15M4.500 16h15"/>');
const logo = (width) =>
  `<svg class="logo-mark" viewBox="0 0 719.11 124" width="${width}" height="${Math.round((width * 124) / 719.11)}" role="img" aria-label="Betterlink"><use href="#logo"/></svg>`;

function structuredData(page, language) {
  const address = SITE + language.folder + page.path;
  const home = SITE + language.folder;
  const graph = page.isHome
    ? [
        { '@type': 'WebSite', '@id': `${SITE}#site`, url: SITE, name: 'Betterlink' },
        {
          '@type': 'SoftwareApplication', name: 'Betterlink', url: address, inLanguage: language.code, description: page.description,
          applicationCategory: 'UtilitiesApplication', operatingSystem: 'Windows 10, Windows 11', softwareVersion: RELEASE, downloadUrl: DOWNLOAD,
          image: `${SITE}img/share.png`, license: `${GITHUB}/blob/main/LICENSE`, isAccessibleForFree: true,
          offers: { '@type': 'Offer', price: '0', priceCurrency: 'USD' }, sameAs: [GITHUB, ...SOCIALS.map(({ address }) => address)],
        },
      ]
    : [
        {
          '@type': 'BreadcrumbList',
          itemListElement: [
            { '@type': 'ListItem', position: 1, name: 'Betterlink', item: home },
            ...(page.slug ? [{ '@type': 'ListItem', position: 2, name: '{{Guides}}', item: `${home}guides/` }] : []),
            { '@type': 'ListItem', position: page.slug ? 3 : 2, name: page.title, item: address },
          ],
        },
      ];
  return `  <script type="application/ld+json">${JSON.stringify({ '@context': 'https://schema.org', '@graph': graph }).replaceAll('<', '\\u003c')}</script>\n`;
}

function head(page, language, versions) {
  const address = SITE + language.folder + page.path;
  const others = versions.length > 1 ? [...versions.map(({ code, folder }) => [code, folder]), ['x-default', '']] : [];
  const found = page.isHidden
    ? '  <meta name="robots" content="noindex">\n'
    : `  <meta name="description" content="${page.description}">
  <link rel="canonical" href="${address}">
${others.map(([code, folder]) => `  <link rel="alternate" hreflang="${code}" href="${SITE}${folder}${page.path}">\n`).join('')}  <meta property="og:site_name" content="Betterlink">
  <meta property="og:locale" content="${language.locale}">
  <meta property="og:type" content="${page.slug ? 'article' : 'website'}">
  <meta property="og:url" content="${address}">
  <meta property="og:title" content="${page.title}">
  <meta property="og:description" content="${page.description}">
  <meta property="og:image" content="${SITE}img/share.png">
  <meta property="og:image:width" content="1200">
  <meta property="og:image:height" content="630">
  <meta property="og:image:alt" content="{{A link from Outlook goes through a Betterlink rule and opens in the Work profile of Edge.}}">
  <meta name="twitter:card" content="summary_large_image">
${structuredData(page, language)}`;
  const styles = page.isHome ? ['style', 'window', 'panel', 'pages', 'scene'] : ['style', 'pages'];
  const scripts = page.isHome ? ['menu', 'window', 'flow', 'sets', 'scene', 'panel'] : ['menu'];
  return `<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>${page.title}</title>
  <meta http-equiv="Content-Security-Policy" content="${CSP}">
  <meta name="referrer" content="strict-origin-when-cross-origin">
  <meta name="theme-color" content="#ffffff" media="(prefers-color-scheme: light)">
  <meta name="theme-color" content="#0e1013" media="(prefers-color-scheme: dark)">
  <meta name="color-scheme" content="light dark">
${found}  <script src="[[root]]theme.js"></script>
  <link rel="icon" href="[[root]]img/icon.svg" type="image/svg+xml">
  <link rel="apple-touch-icon" href="[[root]]img/icon-180.png">
  <link rel="preload" href="[[root]]fonts/overpass.woff2" as="font" type="font/woff2" crossorigin>
${styles.map((name) => `  <link rel="stylesheet" href="[[root]]${name}.css">\n`).join('')}${scripts.map((name) => `  <script src="[[root]]${name}.js" defer></script>\n`).join('')}</head>`;
}

function languageMenu(page, language, versions) {
  if (versions.length < 2) return '';
  const items = versions.map(
    (one) => `<li><a href="[[root]]${one.folder}${page.path}" lang="${one.code}" hreflang="${one.code}"${one === language ? ' aria-current="true"' : ''}>${one.name}</a></li>`,
  );
  return `<details class="languages"><summary aria-label="{{Language}}" title="{{Language}}">${GLOBE}</summary><ul>${items.join('')}</ul></details>`;
}

const top = (page, language, versions) => `  <header class="top wrap">
    <a href="[[to:]]" class="logo">${logo(151)}</a>
    <nav id="nav" aria-label="{{Main menu}}">
      <a href="[[to:]]#rules">{{Rules}}</a>
      <a href="[[to:]]#spaces">{{Spaces}}</a>
      <a href="[[to:]]#extension">{{Extension}}</a>
      <a href="[[to:guides/]]">{{Guides}}</a>
      <a href="[[to:compare/]]">{{Compare}}</a>
      <a href="[[github]]">GitHub</a>
    </nav>
    <div class="tools">${languageMenu(page, language, versions)}<button type="button" class="theme" aria-label="{{Switch between light and dark}}" title="{{Light or dark}}" hidden>${themeIcons}</button><button type="button" class="menu" aria-label="{{Main menu}}" aria-expanded="false" aria-controls="nav">${BARS}</button><a class="button slim" href="[[download]]">{{Download}}</a></div>
  </header>`;

const bottom = `  <footer>
    <div class="wrap">
      <div class="about">
        ${logo(139)}
        <p>{{The link router for Windows. Free and open source.}}</p>
        <div class="socials">
          <a class="social" href="[[github]]" aria-label="{{Betterlink on GitHub}}" title="GitHub">${github}</a>
${SOCIALS.map(({ name, address, drawing }) => `          <a class="social" href="${address}" aria-label="${name}" title="${name}">${drawing}</a>\n`).join('')}        </div>
      </div>
      <nav aria-label="Betterlink">
        <p>Betterlink</p>
        <a href="[[to:]]#rules">{{Rules}}</a>
        <a href="[[to:]]#spaces">{{Spaces}}</a>
        <a href="[[to:]]#extension">{{Browser extension}}</a>
        <a href="[[to:compare/]]">{{Compare}}</a>
        <a href="[[download]]">{{Download}}</a>
      </nav>
      <nav aria-label="{{Help}}">
        <p>{{Help}}</p>
        <a href="[[to:guides/]]">{{Guides}}</a>
        <a href="[[to:]]#questions">{{Questions}}</a>
        <a href="[[to:whats-new/]]" hreflang="en">{{What’s new}}</a>
        <a href="[[github]]/issues">{{Report a problem}}</a>
      </nav>
      <nav aria-label="{{Legal}}">
        <p>{{Legal}}</p>
        <a href="[[to:privacy/]]" hreflang="en">{{Privacy}}</a>
        <a href="[[github]]/blob/main/LICENSE">{{MIT licence}}</a>
      </nav>
      <div class="end">
        <p>© 2027 Betterlink</p>
        <p>{{Browser and product names and logos are trademarks of their owners, who neither made nor endorse Betterlink.}}</p>
      </div>
    </div>
  </footer>`;

export const layout = (page, language, versions) => `<!doctype html>
<!-- Made by scripts/site.mjs. Change the sources in site/ instead. -->
<html lang="${language.code}">
${head(page, language, versions)}
<body>
  <svg hidden>${logoSymbol}</svg>
  <a class="skip" href="#main">{{Skip to content}}</a>
  ${frame}
${top(page, language, versions)}

  <main id="main"${page.isHome ? '' : ` class="prose${page.isWide ? ' wide' : ''}"`}>
${page.body}  </main>

${bottom}
</body>
</html>
`;

/** The button that phones use to pass the page on to a PC instead. */
const GET = `<div class="get" data-copied="{{Link copied. Open it on your PC.}}"><a class="button" href="[[download]]">{{Download for Windows}}</a><button type="button" class="button" hidden>{{Send this to my PC}}</button><p class="small" role="status" hidden>{{Betterlink runs on Windows, not on this device.}}</p></div>`;
const guideList = (current) =>
  `<ul class="guides">${GUIDES.filter(({ slug }) => slug !== current).map(({ slug, title }) => `<li><a href="[[to:guides/${slug}/]]">{{${title}}}</a></li>`).join('')}</ul>`;

/** Fills in the places between [[ and ]]. Texts can have links in them, so those come after the translation. */
export function complete(html, page, language, pages, translate) {
  const depth = (language.folder + page.path).split('/').length - 1;
  // A page that is not found can be at any depth.
  const root = page.isHidden ? '/' : '../'.repeat(depth) || './';
  const to = (target) => {
    const found = pages.find((other) => other.path === target);
    if (!found) throw new Error(`No page ${target} for a link in ${page.path}`);
    return root + (found.isEnglishOnly ? '' : language.folder) + target;
  };
  const parts = { root, get: GET, guidelist: guideList(page.slug), github: GITHUB, download: DOWNLOAD };
  const fill = (text) =>
    text.replace(/\[\[(\w+)\]\]/g, (all, name) => {
      if (!(name in parts)) throw new Error(`Unknown place ${all}`);
      return parts[name];
    });
  // Twice, because some parts have places of their own.
  return translate(fill(fill(html))).replace(/\[\[to:([^\]]*)\]\]/g, (_, target) => to(target));
}
