// The page with the changes of each version, made from the changelog of the app.
const MONTHS = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];

const escape = (text) => text.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');
const inline = (text) => escape(text.replace(/\s*\n\s*/g, ' ').trim()).replace(/\*\*(.+?)\*\*/g, '<strong>$1</strong>').replace(/`(.+?)`/g, '<code>$1</code>');

function parts(text) {
  const [intro, ...items] = text.trim().split(/^- /m);
  const list = items.map((item) => `      <li>${inline(item)}</li>\n`).join('');
  return `${intro.trim() ? `    <p>${inline(intro)}</p>\n` : ''}${list ? `    <ul>\n${list}    </ul>\n` : ''}`;
}

const isNewer = (a, b) => a.localeCompare(b, 'en', { numeric: true }) > 0;

export function newsPage(changelog, release) {
  const versions = changelog.split(/^## /m).slice(1).map((entry) => {
    const [, version, year, month, day] = /^([\d.]+) \((\d+)-(\d+)-(\d+)\)/.exec(entry) ?? [];
    if (!version) throw new Error(`Cannot read this version in CHANGELOG.md: ${entry.slice(0, 40)}`);
    return { version, date: `${Number(day)} ${MONTHS[month - 1]} ${year}`, iso: `${year}-${month}-${day}`, text: entry.slice(entry.indexOf('\n')) };
  });
  const shown = versions.filter(({ version }) => !isNewer(version, release));
  if (shown[0]?.version !== release) throw new Error(`CHANGELOG.md has no ${release}`);
  return {
    path: 'whats-new/',
    title: 'What’s new in Betterlink',
    description: 'The changes in every version of Betterlink, the link router for Windows.',
    isEnglishOnly: true,
    body: `    <h1>What’s new</h1>
    <p>Betterlink tells you when there is a newer version. Under <strong>About</strong> you can let it install new versions by itself.</p>
${shown.map(({ version, date, iso, text }) => `    <h2 id="v${version}">${version} <time datetime="${iso}">${date}</time></h2>\n${parts(text)}`).join('')}`,
  };
}
