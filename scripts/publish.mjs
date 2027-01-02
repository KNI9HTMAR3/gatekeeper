// Publishes a signed setup file as a GitHub release.
//
//   node scripts/publish.mjs <folder>\Betterlink-Setup-<version>.exe [--dry-run]
//
// Needs the GitHub CLI, signed in. Run it in a clone whose newest commit is on
// GitHub. Everything that would leave installed copies without a usable update
// is checked first, and the published files are checked once more afterwards.
import { execFileSync, spawnSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { parseArgs } from 'node:util';
import { isSigned, versionOf } from './signature.mjs';

const repo = path.dirname(import.meta.dirname);
const { values, positionals } = parseArgs({
  allowPositionals: true,
  options: { 'dry-run': { type: 'boolean', default: false } },
});

function fail(message) {
  console.error(message);
  process.exit(1);
}
const read = (...parts) => readFileSync(path.join(repo, ...parts), 'utf8');
const run = (program, args, options = {}) =>
  execFileSync(program, args, { cwd: repo, encoding: 'utf8', ...options }).trim();

/** Where installed copies look for updates, such as `owner/name`. */
function updateSource() {
  return /"https:\/\/github\.com\/([\w.-]+\/[\w.-]+)\/"/.exec(read('crates', 'core', 'src', 'update', 'mod.rs'))?.[1];
}

/** The text below the version in the changelog, which has to come first. */
function notesFor(version) {
  const [, newest = ''] = read('CHANGELOG.md').split(/^## /m);
  const [heading, ...lines] = newest.split(/\r?\n/);
  const notes = lines.join('\n').trim();
  if (heading.split(' ')[0] !== version || !notes) fail(`CHANGELOG.md does not start with ${version} and its changes.`);
  return notes;
}

function requireVersion(version) {
  const program = /^version = "(.+)"$/m.exec(read('Cargo.toml'))?.[1];
  const window = JSON.parse(read('apps', 'settings', 'package.json')).version;
  if (program !== version || window !== version) {
    fail(`The setup file is ${version}, but the code is ${program} and its settings window ${window}.`);
  }
}

/** The website links straight to the setup file, so it has to name the new one. */
function requireWebsite(version) {
  if (!read('site', 'layout.mjs').includes(`RELEASE = '${version}'`)) fail(`The website does not offer ${version} yet. Change RELEASE in site/layout.mjs.`);
  const check = spawnSync(process.execPath, [path.join(import.meta.dirname, 'site.mjs'), '--check'], { encoding: 'utf8' });
  if (check.status !== 0) fail(`The pages of the website are out of date. Run node scripts/site.mjs.\n${check.stderr}`);
}

/** The commit to tag. It has to be what GitHub shows. */
function publishedCommit(source) {
  if (run('git', ['status', '--porcelain'])) fail('There are changes that are not committed.');
  const commit = run('git', ['rev-parse', 'HEAD']);
  const [remote] = run('git', ['ls-remote', `https://github.com/${source}.git`, 'HEAD']).split(/\s/);
  if (remote !== commit) fail(`The newest commit is not on GitHub yet: ${commit}`);
  return commit;
}

/** Gets the release the way an installed copy does. */
async function requireInstallable(source, version, name, publicKey) {
  const latest = await fetch(`https://api.github.com/repos/${source}/releases/latest`);
  if (!latest.ok) throw new Error(`GitHub answered with error ${latest.status}`);
  const { tag_name: tag } = await latest.json();
  if (tag !== `v${version}`) throw new Error(`GitHub names ${tag} as the newest release`);
  const address = `https://github.com/${source}/releases/download/v${version}/${name}`;
  const [setup, signature] = await Promise.all(
    [address, `${address}.sig`].map(async (url) => {
      const answer = await fetch(url);
      if (!answer.ok) throw new Error(`${url} answered with error ${answer.status}`);
      return Buffer.from(await answer.arrayBuffer());
    }),
  );
  if (!isSigned(version, setup, signature.toString(), publicKey)) {
    throw new Error('the file does not have a valid signature, so delete the release');
  }
}

const [setup] = positionals;
const version = versionOf(setup);
if (!version) fail('Name a file such as Betterlink-Setup-1.2.3.exe');
const file = path.resolve(setup);
const signature = `${file}.sig`;
for (const needed of [file, signature]) if (!existsSync(needed)) fail(`This file is missing: ${needed}`);
const publicKey = read('crates', 'core', 'src', 'update', 'public-key.txt');
if (!isSigned(version, readFileSync(file), readFileSync(signature, 'utf8'), publicKey)) {
  fail('The signature does not belong to this setup file. Sign it again.');
}
requireVersion(version);
requireWebsite(version);
const notes = notesFor(version);
const source = updateSource();
if (!source) fail('The address for updates was not found in crates/core/src/update/mod.rs.');
const commit = publishedCommit(source);

console.log(`Betterlink ${version} for ${source}, commit ${commit.slice(0, 7)}\n\n${notes}\n`);
if (values['dry-run']) {
  console.log('Everything is ready. Nothing was published.');
} else {
  const title = `Betterlink ${version}`;
  const options = ['--repo', source, '--target', commit, '--title', title, '--notes-file', '-', '--latest'];
  console.log(run('gh', ['release', 'create', `v${version}`, file, signature, ...options], { input: notes }));
  await requireInstallable(source, version, path.basename(file), publicKey).catch((e) => fail(`Published, but the check afterwards failed: ${e.message}`));
  console.log('Published. Installed copies find it within a day.');
}
