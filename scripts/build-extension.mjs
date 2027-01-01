// Puts the browser extension together for Chromium and Firefox.
// Usage: node scripts/build-extension.mjs    Result: target/extension
import { execFileSync } from 'node:child_process';
import { cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import path from 'node:path';

const root = path.dirname(import.meta.dirname);
const source = path.join(root, 'extension', 'src');
const output = path.join(root, 'target', 'extension');
const read = (...parts) => readFileSync(path.join(root, ...parts), 'utf8');

const ids = JSON.parse(read('extension', 'id.json'));
const version = /^version = "(.+)"$/m.exec(read('Cargo.toml'))[1];
const shared = { ...JSON.parse(read('extension', 'src', 'manifest.json')), version };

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
    background: { scripts: ['shared.js', 'betterlink.js', 'moving.js', 'hint.js', 'cleaning.js', 'background.js'] },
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
  const zip = path.join(output, `betterlink-${name}-${version}.zip`);
  // The tar of Windows also makes zip files. The one of Git does not.
  const tar = path.join(process.env.SystemRoot, 'System32', 'tar.exe');
  execFileSync(tar, ['-a', '-c', '-f', zip, '-C', folder, '.']);
}
console.log(output);
