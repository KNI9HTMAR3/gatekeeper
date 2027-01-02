// Writes the files that list a published version in winget, the Windows package manager.
//
//   node scripts/winget.mjs <folder>\Betterlink-Setup-<version>.exe
//
// Result: target/winget/manifests/k/KNI9HTMAR3/Betterlink/<version>. Use the very
// file that was published, because winget compares its checksum.
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { versionOf } from './signature.mjs';

const ID = 'KNI9HTMAR3.Betterlink';
const SCHEMA = '1.12.0';
const SOURCE = 'https://github.com/KNI9HTMAR3/betterlink';
const repo = path.dirname(import.meta.dirname);

const [setup] = process.argv.slice(2);
const version = versionOf(setup);
if (!version || !existsSync(setup)) {
  console.error('Name an existing file such as Betterlink-Setup-1.2.3.exe');
  process.exit(1);
}
const checksum = createHash('sha256').update(readFileSync(setup)).digest('hex').toUpperCase();
const changelog = readFileSync(path.join(repo, 'CHANGELOG.md'), 'utf8');
const date = new RegExp(`^## ${version.replaceAll('.', '\\.')} \\((\\d{4}-\\d{2}-\\d{2})\\)`, 'm').exec(changelog)?.[1];
if (!date) {
  console.error(`CHANGELOG.md has no entry with a date for ${version}.`);
  process.exit(1);
}

const file = (type, lines) => `# yaml-language-server: $schema=https://aka.ms/winget-manifest.${type}.${SCHEMA}.schema.json

PackageIdentifier: ${ID}
PackageVersion: ${version}
${lines}
ManifestType: ${type}
ManifestVersion: ${SCHEMA}
`;

const files = {
  [`${ID}.yaml`]: file('version', 'DefaultLocale: en-US'),
  [`${ID}.installer.yaml`]: file('installer', `Platform:
- Windows.Desktop
MinimumOSVersion: 10.0.17763.0
InstallerType: inno
Scope: user
InstallModes:
- interactive
- silent
- silentWithProgress
UpgradeBehavior: install
Protocols:
- http
- https
- betterlink
ProductCode: '{5B0E3C7A-6B1C-4E0B-9A57-3D1C2F8E4A60}_is1'
ReleaseDate: ${date}
Installers:
- Architecture: x64
  InstallerUrl: ${SOURCE}/releases/download/v${version}/Betterlink-Setup-${version}.exe
  InstallerSha256: ${checksum}`),
  [`${ID}.locale.en-US.yaml`]: file('defaultLocale', `PackageLocale: en-US
Publisher: KNI9HTMAR3
PublisherUrl: https://github.com/KNI9HTMAR3
PublisherSupportUrl: ${SOURCE}/issues
PackageName: Betterlink
PackageUrl: ${SOURCE}
License: MIT
LicenseUrl: ${SOURCE}/blob/main/LICENSE
ShortDescription: Link router for Windows. Opens each link in the browser, profile or app you choose.
Description: |-
  Betterlink decides which browser, browser profile or app opens each link you click in Windows.
  Rules match by website, by the app you clicked in, or by a pattern. Hold Shift while clicking to choose in a small popup.
  After installing, choose Betterlink for HTTP and HTTPS under Default apps in the Windows settings.
Moniker: betterlink
Tags:
- browser-picker
- default-browser
- link-router
- links
- url
ReleaseNotesUrl: ${SOURCE}/releases/tag/v${version}`),
};

const folder = path.join(repo, 'target', 'winget', 'manifests', 'k', ...ID.split('.'), version);
mkdirSync(folder, { recursive: true });
for (const [name, text] of Object.entries(files)) writeFileSync(path.join(folder, name), text);
console.log(folder);
