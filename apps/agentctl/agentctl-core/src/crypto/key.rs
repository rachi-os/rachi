use std::fmt;

use aes_gcm::Aes256Gcm;
use aes_gcm::aead::{KeyInit, OsRng};
use zeroize::{Zeroize, ZeroizeOnDrop};

use super::CryptoError;

/// Length of the master key in bytes.
pub const KEY_LEN: usize = 32;

/// The master key. Wiped from memory on drop; never printed.
#[derive(Clone, PartialEq, Eq, Zeroize, ZeroizeOnDrop)]
pub struct Key([u8; KEY_LEN]);

impl Key {
    /// A fresh key from the operating system's random source.
    pub fn generate() -> Self {
        let generated = Aes256Gcm::generate_key(&mut OsRng);
        let mut bytes = [0; KEY_LEN];
        bytes.copy_from_slice(&generated);
        Self(bytes)
    }

    /// Wraps stored key bytes.
    ///
    /// # Errors
    /// [`CryptoError::BadKey`] when the length is not [`KEY_LEN`].
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, CryptoError> {
        <[u8; KEY_LEN]>::try_from(bytes)
            .map(Self)
            .map_err(|_| CryptoError::BadKey)
    }

    /// The raw bytes, for handing the key to the key store.
    pub fn expose(&self) -> &[u8; KEY_LEN] {
        &self.0
    }

    pub(super) fn as_array(&self) -> &[u8; KEY_LEN] {
        &self.0
    }
}

impl fmt::Debug for Key {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Key(..)")
    }
}
