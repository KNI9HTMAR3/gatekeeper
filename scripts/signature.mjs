// What a signature of a setup file covers, and how to check one. The program
// checks the same in crates/core/src/update/signature.rs.
import { createHash, createPublicKey, verify } from 'node:crypto';
import path from 'node:path';

/** Copies from before the app got its new name look for this one. */
export const formerNameOf = (version) => `Gatekeeper-Setup-${version}.exe`;
const SETUP_NAME = /^Betterlink-Setup-(\d+\.\d+\.\d+)\.exe$/;
/** The two numbers one after the other, which is what Windows expects. */
export const SIGNATURE_FORMAT = { dsaEncoding: 'ieee-p1363' };

/** The version in the name of a setup file, or `undefined` for any other file. */
export const versionOf = (file) => SETUP_NAME.exec(path.basename(file ?? ''))?.[1];

/** Contains the version, so that an old setup cannot pass as a new one. */
export const statement = (version, setup) =>
  Buffer.from(`Gatekeeper update\n${version}\n${createHash('sha256').update(setup).digest('hex')}\n`);

/** Two numbers of 32 bytes. As strict as the program, which refuses anything else. */
function pair(text) {
  const [, hex] = /^[ \t\r\n]*([0-9a-f]{128})[ \t\r\n]*$/i.exec(text) ?? [];
  return hex ? Buffer.from(hex, 'hex') : undefined;
}

/** `signature` and `publicKey` as in their files. */
export function isSigned(version, setup, signature, publicKey) {
  const [point, signed] = [pair(publicKey), pair(signature)];
  if (!point || !signed) return false;
  const [x, y] = [point.subarray(0, 32), point.subarray(32)].map((part) => part.toString('base64url'));
  const key = createPublicKey({ key: { kty: 'EC', crv: 'P-256', x, y }, format: 'jwk' });
  return verify('sha256', statement(version, setup), { key, ...SIGNATURE_FORMAT }, signed);
}
