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
    Some(format!("Betterlink update\n{version}\n{hash}\n"))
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
    pub const KEY: &str = "0bddef9985b3e103c7017f8aa80cf7199d53601afa2c18b5d679a6e163f1a8d634278f30e87a7166768319aaa508e486ef976267f892f347e6a33a0db91008d2";
    pub const SIGNATURE: &str = "0858e97fb91154a786d23531eea5990e7a958c43a13bb40577e17dbb2b3611cda1a3fdad0908227843f3009ef8c0a02369a11d36979de4a01f30174bafa4e27b";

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
