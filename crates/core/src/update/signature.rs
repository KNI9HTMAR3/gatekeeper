//! Proves that a setup file was signed with the key of this project, which is
//! kept apart from the place the file comes from. `scripts/signing.mjs` is the
//! other side of this.

use windows::Win32::Security::Cryptography::{
    BCryptDestroyKey, BCryptImportKeyPair, BCryptVerifySignature, BCRYPT_ECCPUBLIC_BLOB,
    BCRYPT_ECDSA_P256_ALG_HANDLE, BCRYPT_ECDSA_PUBLIC_P256_MAGIC, BCRYPT_FLAGS, BCRYPT_KEY_HANDLE,
};

use crate::sys;

/// Bytes of a public key and of a signature: two numbers of 32 bytes each.
const PAIR: usize = 64;

pub struct PublicKey([u8; PAIR]);

struct KeyHandle(BCRYPT_KEY_HANDLE);

impl Drop for KeyHandle {
    fn drop(&mut self) {
        // SAFETY: a valid handle that nothing else destroys.
        let _ = unsafe { BCryptDestroyKey(self.0) };
    }
}

fn pair(hex: &str) -> Option<[u8; PAIR]> {
    let hex = hex.trim().as_bytes();
    if hex.len() != 2 * PAIR || !hex.iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    let mut out = [0; PAIR];
    for (byte, digits) in out.iter_mut().zip(hex.chunks_exact(2)) {
        *byte = u8::from_str_radix(std::str::from_utf8(digits).ok()?, 16).ok()?;
    }
    Some(out)
}

/// What is signed. It contains the version, so that an old setup cannot pass
/// as a new one. The name is an old one, which installed copies still expect.
fn statement(version: &str, setup: &[u8]) -> Option<String> {
    let hash = sys::sha256(setup)?;
    let hash: String = hash.iter().map(|b| format!("{b:02x}")).collect();
    Some(format!("Gatekeeper update\n{version}\n{hash}\n"))
}

impl PublicKey {
    pub fn parse(text: &str) -> Option<Self> {
        let key = Self(pair(text)?);
        // Fails for numbers that are not a point on the curve.
        key.import()?;
        Some(key)
    }

    fn import(&self) -> Option<KeyHandle> {
        let mut blob = Vec::with_capacity(8 + PAIR);
        blob.extend_from_slice(&BCRYPT_ECDSA_PUBLIC_P256_MAGIC.to_le_bytes());
        blob.extend_from_slice(&(PAIR as u32 / 2).to_le_bytes());
        blob.extend_from_slice(&self.0);
        let mut handle = BCRYPT_KEY_HANDLE::default();
        // SAFETY: the blob has the layout of BCRYPT_ECCKEY_BLOB and is passed
        // with its length. The algorithm is a constant that Windows provides.
        unsafe {
            BCryptImportKeyPair(
                BCRYPT_ECDSA_P256_ALG_HANDLE,
                None,
                BCRYPT_ECCPUBLIC_BLOB,
                &mut handle,
                &blob,
                0,
            )
        }
        .is_ok()
        .then_some(KeyHandle(handle))
    }

    /// Whether `signature` was made for this setup file as this version.
    pub fn has_signed(&self, version: &str, setup: &[u8], signature: &str) -> bool {
        let check = || {
            let signature = pair(signature)?;
            let hash = sys::sha256(statement(version, setup)?.as_bytes())?;
            let key = self.import()?;
            // SAFETY: a valid key, and buffers passed with their lengths.
            let status =
                unsafe { BCryptVerifySignature(key.0, None, &hash, &signature, BCRYPT_FLAGS(0)) };
            Some(status.is_ok())
        };
        check().unwrap_or(false)
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// Made by `scripts/signing.mjs` with a key that was thrown away, for a
    /// file with the text "the setup" as version 9.0.0.
    pub const KEY: &str = "2ebd371a7048ac518258d55ea0dbb76fa6b0ed24d01618c123aab26d8f87485c03e9d640043487ed748fda14d1b2cee7edb4a7979c1334f0c6d980e3df9da5d8";
    pub const SIGNATURE: &str = "4c789e43f58ef303299a6ee8c70d65d67dea583b034578e2172a114a927c68f7a5e844a13b5028c728330ac0f49added171e57593186d85e980c3ba523674365";

    #[test]
    fn accepts_only_the_signed_file_as_the_signed_version() {
        let key = PublicKey::parse(KEY).unwrap();
        assert!(key.has_signed("9.0.0", b"the setup", SIGNATURE));
        assert!(key.has_signed("9.0.0", b"the setup", &format!("{SIGNATURE}\r\n")));
        assert!(!key.has_signed("9.0.0", b"the setup!", SIGNATURE));
        assert!(!key.has_signed("9.0.1", b"the setup", SIGNATURE));
        for odd in [
            "",
            "00",
            &"0".repeat(128),
            &"f".repeat(128),
            &"é".repeat(64),
        ] {
            assert!(!key.has_signed("9.0.0", b"the setup", odd));
        }
    }

    #[test]
    fn another_key_does_not_fit() {
        let real = PublicKey::parse(super::super::PUBLIC_KEY).expect("run signing.mjs create");
        assert!(!real.has_signed("9.0.0", b"the setup", SIGNATURE));
        assert!(PublicKey::parse(&"1".repeat(128)).is_none() && PublicKey::parse("").is_none());
    }
}
