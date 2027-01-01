// Collects the licences of everything that is compiled into the programs.
// Usage: node scripts/notices.mjs [--check]
import { execFileSync } from 'node:child_process';
import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import path from 'node:path';

const root = path.join(import.meta.dirname, '..');
const output = path.join(root, 'THIRD-PARTY-NOTICES.txt');
const PROGRAMS = ['gatekeeperd', 'gatekeeper-shim', 'gatekeeper-bridge', 'gatekeeper-settings'];
/** What ends up in the bundled UI. Build tools are not in it. */
const NPM = ['svelte', '@tauri-apps/api', 'tailwindcss'];
const LICENSE_FILE = /^(licen[sc]e|copying|copyright|unlicense|notice)/i;
/** The same terms offered a second time, which MIT makes unnecessary. */
const ALTERNATIVE = /apache|unlicense|zlib|0bsd/i;
/** Licences of parts, kept deeper inside a package. */
const NESTED = { 'regex-syntax': ['src/unicode_tables/LICENSE-UNICODE'] };
const RULE = '-'.repeat(78);

const extra = (name) => readFileSync(path.join(import.meta.dirname, 'licenses', name), 'utf8');
const tidy = (text) => text.replace(/\r\n/g, '\n').replace(/[ \t]+$/gm, '').trim();

/** Some older files are not UTF-8, which would garble the names in them. */
function read(file) {
  const bytes = readFileSync(file);
  try {
    return new TextDecoder('utf-8', { fatal: true }).decode(bytes);
  } catch {
    return new TextDecoder('windows-1252').decode(bytes);
  }
}

/** Licence texts of a package. Where we may choose, MIT is used. */
function textsIn(folder, license, nested = []) {
  const files = readdirSync(folder).filter((f) => LICENSE_FILE.test(f) && !/\.(html|spdx)$/i.test(f));
  const isChoice = !/ AND /.test(license);
  const hasMit = files.some((f) => /mit/i.test(f));
  const used = isChoice && hasMit ? files.filter((f) => !ALTERNATIVE.test(f)) : files;
  return [...used, ...nested].map((f) => tidy(read(path.join(folder, f))));
}

function crates() {
  const args = ['metadata', '--format-version', '1', '--locked', '--filter-platform', 'x86_64-pc-windows-msvc'];
  const meta = JSON.parse(execFileSync('cargo', args, { cwd: root, maxBuffer: 2 ** 28, stdio: ['ignore', 'pipe', 'inherit'] }));
  const nodes = new Map(meta.resolve.nodes.map((n) => [n.id, n]));
  const shipped = new Set();
  const visit = (id) => {
    if (shipped.has(id)) return;
    shipped.add(id);
    // `null` is a normal dependency, as opposed to one for tests or builds.
    for (const d of nodes.get(id).deps) if (d.dep_kinds.some((k) => k.kind === null)) visit(d.pkg);
  };
  meta.packages.filter((p) => PROGRAMS.includes(p.name)).forEach((p) => visit(p.id));
  return meta.packages.filter((p) => shipped.has(p.id) && p.source).map((p) => ({
    name: `${p.name} ${p.version}`,
    license: p.license ?? '',
    source: `https://crates.io/crates/${p.name}/${p.version}`,
    texts: textsIn(path.dirname(p.manifest_path), p.license ?? '', NESTED[p.name]),
  }));
}

const packages = () =>
  NPM.map((name) => {
    const folder = path.join(root, 'apps/settings/node_modules', name);
    if (!existsSync(folder)) throw new Error(`${name} is not installed. Run npm ci in apps/settings first.`);
    const { version, license } = JSON.parse(readFileSync(path.join(folder, 'package.json'), 'utf8'));
    return { name: `${name} ${version}`, license, source: `https://www.npmjs.com/package/${name}/v/${version}`, texts: textsIn(folder, license) };
  });

/** Packages published without their licence file, and code that is no package. */
function withGaps(found) {
  const textOf = (name) => found.find((p) => p.name.startsWith(`${name} `))?.texts ?? [];
  const missing = {
    'alloc-stdlib': () => textOf('alloc-no-stdlib'),
    selectors: () => textOf('cssparser'),
    qrcodegen: () => [extra('qrcodegen.txt')],
    'webview2-com': () => [extra('webview2-com.txt')],
    'webview2-com-macros': () => [extra('webview2-com.txt')],
    'webview2-com-sys': () => [extra('webview2-com.txt')],
  };
  const complete = found.map((p) => (p.texts.length > 0 ? p : { ...p, texts: (missing[p.name.split(' ')[0]]?.() ?? []).map(tidy) }));
  const unicode = textOf('regex-syntax').find((t) => /unicode/i.test(t));
  const apache = textOf('tao').find((t) => t.includes('Apache License'));
  return [
    ...complete,
    { name: 'Rust standard library', license: 'MIT OR Apache-2.0', source: 'https://github.com/rust-lang/rust', texts: [extra('rust.txt'), extra('foldhash.txt'), unicode] },
    { name: 'Microsoft WebView2 loader', license: 'BSD-3-Clause', source: 'https://www.nuget.org/packages/Microsoft.Web.WebView2', texts: [extra('webview2-loader.txt')] },
    { name: 'Material Symbols by Google (recoloured)', license: 'Apache-2.0', source: 'https://github.com/google/material-design-icons', texts: [apache] },
  ].map((p) => ({ ...p, texts: p.texts.filter(Boolean).map(tidy) }));
}

function render(all) {
  const byText = new Map();
  for (const p of all) for (const text of p.texts) byText.set(text, [...(byText.get(text) ?? []), p]);
  const parts = [...byText].map(([text, users]) => {
    const list = users.map((p) => `${p.name} (${p.license})\n  ${p.source}`).sort();
    return `${RULE}\n${[...new Set(list)].join('\n')}\n${RULE}\n\n${text}`;
  });
  const intro = `Betterlink contains the open-source software listed here, each under its own
licence. The source code of every package is available, unchanged, at the
address next to its name.

SQLite, which is also included, is in the public domain.

Names and logos of browsers and other products are trademarks of their owners,
who neither made nor endorse Betterlink.`;
  return `${intro}\n\n${parts.sort().join('\n\n')}\n`;
}

const all = withGaps([...crates(), ...packages()]);
const without = all.filter((p) => p.texts.length === 0).map((p) => p.name);
if (without.length > 0) throw new Error(`No licence text for: ${without.join(', ')}`);
const text = render(all);
if (process.argv.includes('--check')) {
  const current = existsSync(output) ? readFileSync(output, 'utf8').replace(/\r\n/g, '\n') : '';
  if (current !== text) throw new Error('THIRD-PARTY-NOTICES.txt is out of date. Run: node scripts/notices.mjs');
  console.log(`Up to date: ${all.length} packages`);
} else {
  writeFileSync(output, text);
  console.log(`${all.length} packages, ${Math.round(text.length / 1024)} KB`);
}
