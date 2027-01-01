// Creates the key that updates are signed with, and signs setup files.
//
//   node scripts/signing.mjs create [--replace]
//   node scripts/signing.mjs sign target\installer\Betterlink-Setup-<version>.exe
//
// The private key stays outside this repository, encrypted with a passphrase.
// Whoever has both can publish updates that installed copies accept. Without
// them, installed copies can never be updated again: keep a backup.
import {
  createCipheriv,
  createDecipheriv,
  createPrivateKey,
  createPublicKey,
  generateKeyPairSync,
  randomBytes,
  scryptSync,
  sign,
} from 'node:crypto';
import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import path from 'node:path';
import { parseArgs } from 'node:util';
import { isSigned, SIGNATURE_FORMAT, statement, versionOf } from './signature.mjs';

const MIN_PASSPHRASE = 14;
/** Makes every guess at the passphrase of a stolen key file slow. */
const SCRYPT = { N: 2 ** 17, r: 8, p: 1, maxmem: 256 * 1024 * 1024 };
const CIPHER = 'aes-256-gcm';
const repo = path.dirname(import.meta.dirname);

const { values, positionals } = parseArgs({
  allowPositionals: true,
  options: {
    // Other places, for tests.
    key: { type: 'string' },
    public: { type: 'string' },
    replace: { type: 'boolean', default: false },
  },
});

const isTest = Boolean(values.key && values.public);
const keyFile = values.key ?? path.join(homedir(), 'Betterlink signing key', 'update-key.json');
const publicFile = values.public ?? path.join(repo, 'crates', 'core', 'src', 'update', 'public-key.txt');

function fail(message) {
  console.error(message);
  process.exit(1);
}

/** Asks in a window. `minLength` asks for a new passphrase, twice. */
function ask(minLength = 0) {
  console.log('A window asks for the passphrase.');
  const script = path.join(import.meta.dirname, 'passphrase.ps1');
  const options = ['-NoProfile', '-STA', '-ExecutionPolicy', 'Bypass', '-File', script, '-MinLength', `${minLength}`];
  const { status, stdout } = spawnSync('powershell.exe', options, {
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', 'inherit'],
  });
  if (status !== 0) fail('Cancelled. Nothing was changed.');
  return Buffer.from(stdout.trim(), 'base64').toString('utf8');
}

/** Tests cannot use the window. The real key never takes its passphrase from here. */
const given = isTest ? process.env.BETTERLINK_TEST_PASSPHRASE : undefined;

/** The two coordinates, which is what Windows expects. */
function coordinates(key) {
  const { x, y } = createPublicKey(key).export({ format: 'jwk' });
  return Buffer.concat([Buffer.from(x, 'base64url'), Buffer.from(y, 'base64url')]).toString('hex');
}

function encrypt(data, passphrase) {
  const [salt, iv] = [randomBytes(16), randomBytes(12)];
  const cipher = createCipheriv(CIPHER, scryptSync(passphrase, salt, 32, SCRYPT), iv);
  const body = Buffer.concat([cipher.update(data), cipher.final()]);
  const hex = { salt, iv, tag: cipher.getAuthTag(), key: body };
  return JSON.stringify(Object.fromEntries(Object.entries(hex).map(([k, v]) => [k, v.toString('hex')])), null, 2);
}

function decrypt(text, passphrase) {
  const { salt, iv, tag, key } = Object.fromEntries(
    Object.entries(JSON.parse(text)).map(([k, v]) => [k, Buffer.from(v, 'hex')]),
  );
  const decipher = createDecipheriv(CIPHER, scryptSync(passphrase, salt, 32, SCRYPT), iv, { authTagLength: 16 });
  decipher.setAuthTag(tag);
  return Buffer.concat([decipher.update(key), decipher.final()]);
}

function create() {
  if (existsSync(keyFile)) fail(`There is a key already, and it was not changed: ${keyFile}`);
  if (existsSync(publicFile) && !values.replace) {
    fail(
      'This project has a key already. Restore its private key from your backup instead.\n' +
        'With a new key, copies that are already installed refuse every update. If you want that, add --replace.',
    );
  }
  const passphrase = given ?? ask(MIN_PASSPHRASE);
  const { privateKey } = generateKeyPairSync('ec', { namedCurve: 'P-256' });
  const text = encrypt(privateKey.export({ type: 'pkcs8', format: 'der' }), passphrase);
  mkdirSync(path.dirname(keyFile), { recursive: true });
  writeFileSync(keyFile, `${text}\n`, { flag: 'wx' });
  writeFileSync(publicFile, `${coordinates(privateKey)}\n`);
  console.log(`\nPrivate key:  ${keyFile}\nPublic key:   ${publicFile}\n`);
  console.log('Back up the private key file and its passphrase, in two different places.');
}

function signSetup(file) {
  const version = versionOf(file);
  if (!version) fail('Name a file such as Betterlink-Setup-1.2.3.exe');
  if (!existsSync(keyFile)) fail(`The private key is not here: ${keyFile}`);
  const text = readFileSync(keyFile, 'utf8');
  const passphrase = given ?? ask();
  let key;
  try {
    key = createPrivateKey({ key: decrypt(text, passphrase), format: 'der', type: 'pkcs8' });
  } catch {
    fail('That passphrase does not open the key.');
  }
  const publicKey = coordinates(key);
  if (publicKey !== readFileSync(publicFile, 'utf8').trim()) {
    fail('This key does not belong to the public key in the program. Installed copies would refuse it.');
  }
  // A setup file from before a change of keys would cut its users off.
  const program = path.join(repo, 'target', 'release', 'betterlinkd.exe');
  if (!isTest && !(existsSync(program) && readFileSync(program).includes(publicKey))) {
    fail('The programs in target\\release were not built with this key. Build the setup file again.');
  }
  const data = statement(version, readFileSync(file));
  const signature = sign('sha256', data, { key, ...SIGNATURE_FORMAT }).toString('hex');
  if (!isSigned(version, readFileSync(file), signature, publicKey)) fail('The signature is wrong.');
  writeFileSync(`${file}.sig`, `${signature}\n`);
  console.log(`Signed as version ${version}: ${file}.sig`);
}

const [command, file] = positionals;
if (command === 'create') create();
else if (command === 'sign') signSetup(file);
else fail('Use "create" or "sign <setup file>".');
