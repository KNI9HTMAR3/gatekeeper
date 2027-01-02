// Puts the browser extension together for Chromium and Firefox.
// Usage: node scripts/build-extension.mjs    Result: target/extension
import { execFileSync } from 'node:child_process';
import { cpSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import path from 'node:path';

const root = path.dirname(import.meta.dirname);
const source = path.join(root, 'extension', 'src');
const output = path.join(root, 'target', 'extension');
const read = (...parts) => readFileSync(path.join(root, ...parts), 'utf8');

const ids = JSON.parse(read('extension', 'id.json'));
const version = /^version = "(.+)"$/m.exec(read('Cargo.toml'))[1];
const shared = { ...JSON.parse(read('extension', 'src', 'manifest.json')), version };

// The same as in texts.js.
const idOf = (text) => text.replace(/[^A-Za-z0-9]+/g, '_').slice(0, 100);
const messagesOf = (texts) => {
  const messages = Object.entries(texts).map(([text, message]) => [idOf(text), { message }]);
  // Browsers do not tell capital letters apart here.
  const ids = new Set(messages.map(([id]) => id.toLowerCase()));
  if (ids.size !== messages.length) throw new Error('Two texts of the extension have the same id');
  return Object.fromEntries(messages);
};
/** What browsers call languages, where that differs. */
const FOLDERS = { 'pt-BR': 'pt_BR', 'zh-Hans': 'zh_CN' };

// Browsers translate the manifest themselves.
const described = [shared.description, shared.action.default_title, shared.commands['send-page'].description];
const inEnglish = Object.fromEntries(described.map((text) => [text, text]));
const message = (text) => `__MSG_${idOf(text)}__`;
shared.default_locale = 'en';
shared.description = message(shared.description);
shared.action.default_title = message(shared.action.default_title);
shared.commands['send-page'].description = message(shared.commands['send-page'].description);

const locales = {
  en: messagesOf({ 'language code': 'en', ...inEnglish }),
  ...Object.fromEntries(
    readdirSync(path.join(root, 'i18n', 'extension')).map((file) => {
      const code = path.basename(file, '.json');
      const texts = JSON.parse(read('i18n', 'extension', file));
      return [FOLDERS[code] ?? code, messagesOf({ 'language code': code, ...texts })];
    }),
  ),
};

const manifests = {
  chromium: {
    ...shared,
    // Gives the extension the same id on every computer. The bridge knows it.
    key: ids.key,
    minimum_chrome_version: '123',
    background: { service_worker: 'background.js' },
  },
  firefox: {
    ...shared,
    background: { scripts: ['texts.js', 'shared.js', 'betterlink.js', 'moving.js', 'hint.js', 'cleaning.js', 'containers.js', 'background.js'] },
    permissions: [...shared.permissions, 'contextualIdentities', 'cookies'],
    // Betterlink hands over links for containers this way.
    protocol_handlers: [{ protocol: 'ext+betterlink', name: 'Betterlink', uriTemplate: '/container.html?link=%s' }],
    browser_specific_settings: {
      gecko: {
        id: ids.firefox,
        strict_min_version: '140.0',
        data_collection_permissions: { required: ['none'] },
      },
    },
  },
};

rmSync(output, { recursive: true, force: true });
for (const [name, manifest] of Object.entries(manifests)) {
  const folder = path.join(output, name);
  mkdirSync(folder, { recursive: true });
  cpSync(source, folder, { recursive: true });
  writeFileSync(path.join(folder, 'manifest.json'), `${JSON.stringify(manifest, null, 2)}\n`);
  for (const [locale, messages] of Object.entries(locales)) {
    const place = path.join(folder, '_locales', locale);
    mkdirSync(place, { recursive: true });
    writeFileSync(path.join(place, 'messages.json'), JSON.stringify(messages));
  }
  const zip = path.join(output, `betterlink-${name}-${version}.zip`);
  // The tar of Windows also makes zip files. The one of Git does not.
  const tar = path.join(process.env.SystemRoot, 'System32', 'tar.exe');
  execFileSync(tar, ['-a', '-c', '-f', zip, '-C', folder, '.']);
}
console.log(output);
