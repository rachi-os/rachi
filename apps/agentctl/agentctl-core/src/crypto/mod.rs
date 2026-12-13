//! AES-256-GCM blobs for the account store.
//!
//! A blob is `magic (4) | nonce (12) | ciphertext + tag`. The associated data
//! is not stored: the caller names the place the blob belongs to, so a blob
//! copied to another account or file fails to open.

mod error;
mod key;

use aes_gcm::aead::{Aead, AeadCore, KeyInit, OsRng, Payload};
use aes_gcm::{Aes256Gcm, Nonce};

pub use error::{CryptoError, errors};
pub use key::{KEY_LEN, Key};

/// Length of the random nonce that follows the magic.
pub const NONCE_LEN: usize = 12;
const TAG_LEN: usize = 16;
const MAGIC_LEN: usize = 4;
const CHECK_AAD: &str = "check";

/// Which program wrote a blob; tells the magic and the check text apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// agentctl: magic `AGC1`.
    Agentctl,
    /// ccswitch, the predecessor: magic `CCS1`. Read for migration only.
    Ccswitch,
}

impl Format {
    const ALL: [Format; 2] = [Format::Agentctl, Format::Ccswitch];

    const fn magic(self) -> &'static [u8; MAGIC_LEN] {
        match self {
            Format::Agentctl => b"AGC1",
            Format::Ccswitch => b"CCS1",
        }
    }

    const fn check_plaintext(self) -> &'static [u8] {
        match self {
            Format::Agentctl => b"agentctl key check v1",
            Format::Ccswitch => b"ccswitch key check v1",
        }
    }

    fn of(blob: &[u8]) -> Option<Format> {
        Format::ALL
            .into_iter()
            .find(|format| blob.starts_with(format.magic()))
    }
}

/// Encrypts `plaintext` into an agentctl (`AGC1`) blob bound to `aad`.
pub fn seal(key: &Key, plaintext: &[u8], aad: &str) -> Result<Vec<u8>, CryptoError> {
    let cipher = Aes256Gcm::new(key.as_array().into());
    let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
    let payload = Payload {
        msg: plaintext,
        aad: aad.as_bytes(),
    };
    let sealed = cipher
        .encrypt(&nonce, payload)
        .map_err(|_| CryptoError::Corrupt)?;
    let mut blob = Vec::with_capacity(MAGIC_LEN + NONCE_LEN + sealed.len());
    blob.extend_from_slice(Format::Agentctl.magic());
    blob.extend_from_slice(&nonce);
    blob.extend_from_slice(&sealed);
    Ok(blob)
}

/// Decrypts a blob of either format; `aad` must be the one it was sealed with.
///
/// # Errors
/// [`CryptoError::Corrupt`] for a blob too short or with an unknown magic,
/// [`CryptoError::BadKey`] for a wrong key, wrong `aad` or a changed byte.
pub fn unseal(key: &Key, blob: &[u8], aad: &str) -> Result<Vec<u8>, CryptoError> {
    unseal_with_format(key, blob, aad).map(|(_, plaintext)| plaintext)
}

fn unseal_with_format(key: &Key, blob: &[u8], aad: &str) -> Result<(Format, Vec<u8>), CryptoError> {
    let format = Format::of(blob).ok_or(CryptoError::Corrupt)?;
    if blob.len() < MAGIC_LEN + NONCE_LEN + TAG_LEN {
        return Err(CryptoError::Corrupt);
    }
    let (nonce, sealed) = blob[MAGIC_LEN..].split_at(NONCE_LEN);
    let payload = Payload {
        msg: sealed,
        aad: aad.as_bytes(),
    };
    Aes256Gcm::new(key.as_array().into())
        .decrypt(Nonce::from_slice(nonce), payload)
        .map(|plaintext| (format, plaintext))
        .map_err(|_| CryptoError::BadKey)
}

/// The check blob of a store: a known text sealed under `check`, so a wrong key
/// is told apart from a damaged account file.
pub fn make_check(key: &Key) -> Result<Vec<u8>, CryptoError> {
    seal(key, Format::Agentctl.check_plaintext(), CHECK_AAD)
}

/// Confirms that `key` opens the store whose check blob this is. Accepts the
/// check of agentctl and of ccswitch, so migration can test a ccswitch key
/// against `check.enc` before it re-encrypts anything.
///
/// # Errors
/// [`CryptoError::BadKey`] when the key does not open it;
/// [`CryptoError::Corrupt`] when the blob is not a check blob of a known format.
pub fn verify_key(key: &Key, check_blob: &[u8]) -> Result<(), CryptoError> {
    let (format, plaintext) = unseal_with_format(key, check_blob, CHECK_AAD)?;
    if plaintext == format.check_plaintext() {
        Ok(())
    } else {
        Err(CryptoError::BadKey)
    }
}

#[cfg(test)]
mod tests;
